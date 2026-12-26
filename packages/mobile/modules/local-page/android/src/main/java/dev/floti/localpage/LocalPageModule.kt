package dev.floti.localpage

import android.app.Activity
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.browser.customtabs.CustomTabColorSchemeParams
import androidx.browser.customtabs.CustomTabsCallback
import androidx.browser.customtabs.CustomTabsClient
import androidx.browser.customtabs.CustomTabsIntent
import androidx.browser.customtabs.CustomTabsServiceConnection
import expo.modules.kotlin.Promise
import expo.modules.kotlin.exception.Exceptions
import expo.modules.kotlin.exception.toCodedException
import expo.modules.kotlin.functions.Queues
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition

/** Chrome's name for the service of the app that it is to bind to while the page is in sight. Other browsers read it too. */
private const val KEEP_ALIVE = "android.support.customtabs.extra.KEEP_ALIVE"

class LocalPageModule : Module() {
  private val context: Context get() = appContext.reactContext ?: throw Exceptions.ReactContextLost()

  /** A page was opened, and the user has not been back in the app since. */
  private var opened = false
  private var browser: CustomTabsServiceConnection? = null

  override fun definition() = ModuleDefinition {
    Name("FlotiLocalPage")

    Events("shown", "left")

    OnCreate { Held.told = { shown -> if (opened) sendEvent("shown", mapOf("shown" to shown)) } }
    OnDestroy {
      Held.told = {}
      letGo()
    }

    AsyncFunction("show") { address: String, ground: Int, promise: Promise ->
      val activity = appContext.currentActivity ?: throw Exceptions.MissingActivity()
      show(activity, Uri.parse(address), ground, promise)
    }.runOnQueue(Queues.MAIN)

    OnActivityEntersForeground {
      if (opened) {
        opened = false
        letGo()
        sendEvent("left")
      }
    }
  }

  private fun show(activity: Activity, address: Uri, ground: Int, promise: Promise) {
    letGo()
    val named = CustomTabsClient.getPackageName(activity, null)
    if (named == null) {
      open(activity, address, ground, null, null, promise)
      return
    }
    val connection = object : CustomTabsServiceConnection() {
      override fun onCustomTabsServiceConnected(name: ComponentName, client: CustomTabsClient) {
        // It comes again where the browser was started anew.
        if (browser !== this || opened) return
        open(activity, address, ground, named, client, promise)
      }

      override fun onServiceDisconnected(name: ComponentName) {}
    }
    browser = connection
    if (!CustomTabsClient.bindCustomTabsService(activity.applicationContext, named, connection)) {
      browser = null
      open(activity, address, ground, named, null, promise)
    }
  }

  private fun open(activity: Activity, address: Uri, ground: Int, named: String?, client: CustomTabsClient?, promise: Promise) {
    // It keeps the app's process only for a session the app began with it.
    val tab = CustomTabsIntent.Builder(client?.newSession(CustomTabsCallback()))
      .setDefaultColorSchemeParams(CustomTabColorSchemeParams.Builder().setToolbarColor(ground).build())
      .setShowTitle(true)
      .build()
    tab.intent.setPackage(named)
    tab.intent.putExtra(KEEP_ALIVE, Intent().setClassName(activity, Held::class.java.name))
    try {
      opened = true
      tab.launchUrl(activity, address)
      promise.resolve(null)
    } catch (error: RuntimeException) {
      opened = false
      letGo()
      promise.reject(error.toCodedException())
    }
  }

  private fun letGo() {
    browser?.let { context.applicationContext.unbindService(it) }
    browser = null
  }
}
