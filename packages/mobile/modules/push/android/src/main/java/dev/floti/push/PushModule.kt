package dev.floti.push

import android.Manifest
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import expo.modules.interfaces.permissions.Permissions
import expo.modules.kotlin.Promise
import expo.modules.kotlin.exception.Exceptions
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition

private const val CHANGED = "changed"

/** The notifications' switch and what of them is JavaScript's to do. */
class PushModule : Module() {
  override fun definition() = ModuleDefinition {
    Name("FlotiPush")

    Events(CHANGED)

    OnCreate { Push.changed = { sendEvent(CHANGED) } }

    OnDestroy { Push.changed = {} }

    Function("state") { Push.state() }

    AsyncFunction("use") { plan: String -> Push.use(plan) }

    AsyncFunction("off") { Push.off() }

    AsyncFunction("registration") { Push.registration() }

    Function("again") { Push.register() }

    AsyncFunction("askToNotify") { promise: Promise ->
      if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return@AsyncFunction promise.resolve(null)
      Permissions.askForPermissionsWithPermissionsManager(appContext.permissions, promise, Manifest.permission.POST_NOTIFICATIONS)
    }

    Function("openNotifications") {
      val page =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
          Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
        } else {
          Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:${context.packageName}"))
        }
      context.startActivity(page.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }

    Function("seen") { host: String, session: Double -> Push.seen(host, session.toLong()) }

    Function("left") { host: String, session: Double -> Push.left(host, session.toLong()) }

    Function("stand") { host: String, needsYou: List<Double>, finished: List<Double> ->
      Push.shown.stand(host, needsYou.map(Double::toLong).toSet(), finished.map(Double::toLong).toSet())
    }

    AsyncFunction("unsent") { host: String, session: Double -> Answers.unsent(host, session.toLong()) }

    AsyncFunction("drop") { host: String, session: Double, text: String -> Answers.drop(host, session.toLong(), text) }
  }

  private val context: Context
    get() = appContext.reactContext ?: throw Exceptions.ReactContextLost()
}
