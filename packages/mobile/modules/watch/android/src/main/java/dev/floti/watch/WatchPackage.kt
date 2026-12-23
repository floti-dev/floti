package dev.floti.watch

import android.app.Activity
import android.app.Application
import android.content.Context
import android.os.Bundle
import expo.modules.core.interfaces.ApplicationLifecycleListener
import expo.modules.core.interfaces.Package

/** Has the watch know of the app's process and whether the app is in front, before there is any JavaScript. */
class WatchPackage : Package {
  override fun createApplicationLifecycleListeners(context: Context): List<ApplicationLifecycleListener> =
    listOf(
      object : ApplicationLifecycleListener {
        override fun onCreate(application: Application) {
          Watching.begin(application)
          application.registerActivityLifecycleCallbacks(Front())
        }
      }
    )
}

/** The app is in front from its first activity that starts to its last that stops, so a dialog over it changes nothing. */
private class Front : Application.ActivityLifecycleCallbacks {
  private var showing = 0

  override fun onActivityStarted(activity: Activity) {
    if (showing++ == 0) Watching.moved(toFront = true)
  }

  override fun onActivityStopped(activity: Activity) {
    // One made anew for another size of screen is back at once.
    if (--showing == 0 && !activity.isChangingConfigurations) Watching.moved(toFront = false)
  }

  override fun onActivityCreated(activity: Activity, state: Bundle?) {}

  override fun onActivityResumed(activity: Activity) {}

  override fun onActivityPaused(activity: Activity) {}

  override fun onActivitySaveInstanceState(activity: Activity, state: Bundle) {}

  override fun onActivityDestroyed(activity: Activity) {}
}
