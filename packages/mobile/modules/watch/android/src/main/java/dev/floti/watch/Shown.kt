package dev.floti.watch

import android.app.Notification
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.core.app.NotificationChannelCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat

private const val NEEDS_YOU = "needs-you"
private const val FINISHED = "finished"
private const val STANDING = "watching"

/** A session's notifications share it and differ by their tag. */
private const val SESSION_ID = 2

/** The one the system shows in place of several sessions' until it is opened up. */
private const val ALL_ID = 3
private const val SESSIONS = "sessions"

/** The app's notifications. Each session has one at most, and the lock screen shows none of its words. */
internal class Shown(private val app: Context) {
  private val manager = NotificationManagerCompat.from(app)

  init {
    fun channel(id: String, importance: Int, name: String) =
      NotificationChannelCompat.Builder(id, importance).setName(name).build()
    manager.createNotificationChannelsCompat(
      listOf(
        channel(NEEDS_YOU, NotificationManagerCompat.IMPORTANCE_HIGH, "Needs you"),
        channel(FINISHED, NotificationManagerCompat.IMPORTANCE_DEFAULT, "Finished"),
        channel(STANDING, NotificationManagerCompat.IMPORTANCE_LOW, "Watching"),
      )
    )
  }

  val allowed: Boolean get() = manager.areNotificationsEnabled()

  @Suppress("MissingPermission") // The service runs only while it is given.
  fun post(host: String, session: Long, needsYou: Boolean, alert: Boolean, title: String, body: String, computer: String) {
    val tag = tag(host, session)
    // One the user swiped away does not come back to say more.
    if (!alert && manager.activeNotifications.none { it.tag == tag }) return
    // Only this app is given it, whatever else takes such a link.
    val opens = Intent(Intent.ACTION_VIEW, Uri.parse("floti://session/$host/$session")).setPackage(app.packageName)
    val note =
      NotificationCompat.Builder(app, if (needsYou) NEEDS_YOU else FINISHED)
        .setSmallIcon(R.drawable.floti_mark)
        .setContentTitle(title)
        .setContentText(body)
        .setStyle(NotificationCompat.BigTextStyle().bigText(body))
        .setSubText(computer.ifEmpty { null })
        .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
        .setOnlyAlertOnce(!alert)
        .setAutoCancel(true)
        .setContentIntent(PendingIntent.getActivity(app, 0, opens, PendingIntent.FLAG_IMMUTABLE))
        .setGroup(SESSIONS)
        .setGroupAlertBehavior(NotificationCompat.GROUP_ALERT_CHILDREN)
    manager.notify(tag, SESSION_ID, note.build())
    manager.notify(ALL_ID, all())
  }

  /**
   * What stands for all of them. The system makes one of its own where an app
   * has none, and a tap on that takes every session's down.
   */
  private fun all(): Notification =
    NotificationCompat.Builder(app, FINISHED)
      .setSmallIcon(R.drawable.floti_mark)
      .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
      .setGroup(SESSIONS)
      .setGroupSummary(true)
      .setGroupAlertBehavior(NotificationCompat.GROUP_ALERT_CHILDREN)
      .setContentIntent(opensApp())
      .build()

  fun takeDown(host: String, session: Long) {
    val tag = tag(host, session)
    manager.cancel(tag, SESSION_ID)
    // It may still be listed for a moment.
    if (manager.activeNotifications.none { it.id == SESSION_ID && it.tag != tag }) manager.cancel(ALL_ID)
  }

  private fun opensApp(): PendingIntent? =
    app.packageManager.getLaunchIntentForPackage(app.packageName)?.let {
      PendingIntent.getActivity(app, 0, it, PendingIntent.FLAG_IMMUTABLE)
    }

  fun takeAllDown() = manager.cancelAll()

  /** The service's own entry. */
  fun standing(text: String): Notification {
    val off = Intent(app, Commands::class.java).setAction(TURN_OFF)
    return NotificationCompat.Builder(app, STANDING)
      .setSmallIcon(R.drawable.floti_mark)
      .setContentTitle(text)
      .setOngoing(true)
      .setSilent(true)
      .setShowWhen(false)
      .setContentIntent(opensApp())
      .addAction(0, "Turn off", PendingIntent.getBroadcast(app, 0, off, PendingIntent.FLAG_IMMUTABLE))
      .build()
  }

  @Suppress("MissingPermission")
  fun restand(text: String) = manager.notify(WatchService.ENTRY, standing(text))

  private fun tag(host: String, session: Long) = "$host/$session"
}
