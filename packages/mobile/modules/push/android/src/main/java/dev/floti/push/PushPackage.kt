package dev.floti.push

import android.app.Activity
import android.app.Application
import android.content.Context
import android.os.Bundle
import expo.modules.core.interfaces.ApplicationLifecycleListener
import expo.modules.core.interfaces.Package

/** Has `Push` there in every process of the app, a message's or a button's too, and knowing whether the app is in front. */
class PushPackage : Package {
  override fun createApplicationLifecycleListeners(context: Context): List<ApplicationLifecycleListener> =
    listOf(
      object : ApplicationLifecycleListener {
        override fun onCreate(application: Application) {
          Push.begin(application)
          application.registerActivityLifecycleCallbacks(Front())
        }
      }
    )
}

/** The app is in front from its first activity that starts to its last that stops, so a dialog over it changes nothing. */
private class Front : Application.ActivityLifecycleCallbacks {
  override fun onActivityStarted(activity: Activity) = Push.moved(shows = true)

  override fun onActivityStopped(activity: Activity) = Push.moved(shows = false)

  override fun onActivityCreated(activity: Activity, state: Bundle?) {}

  override fun onActivityResumed(activity: Activity) {}

  override fun onActivityPaused(activity: Activity) {}

  override fun onActivitySaveInstanceState(activity: Activity, state: Bundle) {}

  override fun onActivityDestroyed(activity: Activity) {}
}
