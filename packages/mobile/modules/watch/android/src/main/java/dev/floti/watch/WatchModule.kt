package dev.floti.watch

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import expo.modules.interfaces.permissions.Permissions
import expo.modules.kotlin.Promise
import expo.modules.kotlin.exception.Exceptions
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition

private const val CHANGED = "changed"

/** The switch for notifications, as the app's settings have it. */
class WatchModule : Module() {
  override fun definition() = ModuleDefinition {
    Name("FlotiWatch")

    Events(CHANGED)

    OnCreate { Watching.changed = { sendEvent(CHANGED) } }

    OnDestroy { Watching.changed = {} }

    Function("allowed") {
      mapOf(
        "on" to Watching.on,
        "notifications" to Watching.notifications,
        "unrestricted" to context.getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(context.packageName),
      )
    }

    AsyncFunction("watch") { plan: String -> Watching.watch(plan) }

    AsyncFunction("off") { promise: Promise -> Watching.off { promise.resolve(null) } }

    AsyncFunction("askToNotify") { promise: Promise ->
      if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return@AsyncFunction promise.resolve(null)
      Permissions.askForPermissionsWithPermissionsManager(appContext.permissions, promise, Manifest.permission.POST_NOTIFICATIONS)
    }

    Function("askToRun") { askToRun() }

    Function("openNotifications") {
      val page =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
          Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
        } else {
          Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:${context.packageName}"))
        }
      open(page)
    }

    Function("seen") { host: String, session: Double -> Watching.seen(host, session.toLong()) }
  }

  private val context: Context
    get() = appContext.reactContext ?: throw Exceptions.ReactContextLost()

  /** The user turned on what cannot work without it: a connection held while the phone sleeps. */
  @SuppressLint("BatteryLife")
  private fun askToRun() =
    open(Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:${context.packageName}")))

  private fun open(page: Intent) = context.startActivity(page.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
}
