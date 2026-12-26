package dev.floti.localpage

import android.app.Activity
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import androidx.browser.customtabs.CustomTabColorSchemeParams
import androidx.browser.customtabs.CustomTabsCallback
import androidx.browser.customtabs.CustomTabsClient
import androidx.browser.customtabs.CustomTabsIntent
import androidx.browser.customtabs.CustomTabsServiceConnection
import expo.modules.kotlin.Promise
import expo.modules.kotlin.exception.CodedException
import expo.modules.kotlin.exception.Exceptions
import expo.modules.kotlin.exception.toCodedException
import expo.modules.kotlin.functions.Queues
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition

/** Chrome's name for the service of the app that it is to bind to while the page is in sight. Other browsers read it too. */
private const val KEEP_ALIVE = "android.support.customtabs.extra.KEEP_ALIVE"

/** How long the browser has for each step: to answer, to show the page, and to say what became of it. */
private const val PATIENCE_MS = 3_000L

private class Replaced : CodedException("ERR_LOCAL_PAGE", "Another page was opened in its place", null)

class LocalPageModule : Module() {
  private val context: Context get() = appContext.reactContext ?: throw Exceptions.ReactContextLost()
  private val main = Handler(Looper.getMainLooper())

  private var page: Page? = null

  /** Here and not the page's: a second tap may be answered once the first has put the browser over the app. */
  private var inFront = true

  override fun definition() = ModuleDefinition {
    Name("FlotiLocalPage")

    Events("shown", "left")

    OnCreate { Held.changed = { page?.look() } }
    OnDestroy {
      Held.changed = {}
      main.post { page?.end() }
    }

    AsyncFunction("show") { address: String, ground: Int, promise: Promise ->
      val activity = appContext.currentActivity ?: throw Exceptions.MissingActivity()
      page?.end()
      page = Page(activity, Uri.parse(address), ground, promise).also { it.open() }
    }.runOnQueue(Queues.MAIN)

    OnActivityEntersForeground { appCame(true) }
    OnActivityEntersBackground { appCame(false) }
  }

  private fun appCame(front: Boolean) {
    inFront = front
    page?.look()
  }

  /**
   * One page, from the tap until the user has left it. All of it is on the main thread.
   *
   * Chrome puts the app in front both as the page is closed and as it is made small, and says only later which it was:
   * it lets go of [Held], or tells of the small window and keeps [Held] bound. A small window that is dismissed is told
   * by the letting go alone. So the page was left once the app is in front and [Held] is bound no more.
   */
  private inner class Page(
    private val activity: Activity,
    private val address: Uri,
    private val ground: Int,
    /** Null once it was answered. */
    private var promise: Promise?
  ) : CustomTabsCallback() {
    private var browser: CustomTabsServiceConnection? = null
    private var held = Held.bound
    private var inSight = false
    /** The user has it in a small window over the app, which does not show the page itself. */
    private var small = false
    private val unanswered = Runnable { launch(null) }
    private val unseen = Runnable { seen(false) }
    private val untold = Runnable { leave() }

    fun open() {
      val named = CustomTabsClient.getPackageName(activity, null) ?: return launch(null)
      val connection = object : CustomTabsServiceConnection() {
        // It comes again where the browser was started anew.
        override fun onCustomTabsServiceConnected(name: ComponentName, client: CustomTabsClient) = launch(client, named)

        override fun onServiceDisconnected(name: ComponentName) {}
      }
      browser = connection
      if (CustomTabsClient.bindCustomTabsService(activity.applicationContext, named, connection)) {
        main.postDelayed(unanswered, PATIENCE_MS)
      } else {
        launch(null)
      }
    }

    private fun launch(client: CustomTabsClient?, named: String? = null) {
      val asked = promise ?: return
      promise = null
      main.removeCallbacks(unanswered)
      // The browser keeps the app's process, and tells of the page, only for a session the app began with it.
      val session = client?.newSession(this)
      val tab = CustomTabsIntent.Builder(session)
        .setDefaultColorSchemeParams(CustomTabColorSchemeParams.Builder().setToolbarColor(ground).build())
        .setShowTitle(true)
        .build()
      tab.intent.setPackage(named)
      tab.intent.putExtra(KEEP_ALIVE, Intent().setClassName(activity, Held::class.java.name))
      try {
        tab.launchUrl(activity, address)
      } catch (error: RuntimeException) {
        end()
        asked.reject(error.toCodedException())
        return
      }
      if (session != null) {
        // It is as good as in sight, so the app does not count as behind meanwhile.
        seen(true)
        main.postDelayed(unseen, PATIENCE_MS)
      }
      asked.resolve(null)
    }

    override fun onNavigationEvent(event: Int, extras: Bundle?) {
      when (event) {
        TAB_SHOWN -> seen(!small)
        TAB_HIDDEN -> seen(false)
      }
    }

    override fun onMinimized(extras: Bundle) {
      small = true
      seen(false)
      look()
    }

    override fun onUnminimized(extras: Bundle) {
      small = false
      seen(true)
    }

    private fun seen(now: Boolean) {
      main.removeCallbacks(unseen)
      if (page !== this || now == inSight) return
      inSight = now
      sendEvent("shown", mapOf("shown" to now))
    }

    /** Whether the user has left it. */
    fun look() {
      val letGo = held && !Held.bound
      held = Held.bound
      main.removeCallbacks(untold)
      if (page !== this || promise != null || !inFront || (small && held)) return
      // After the lock screen the browser binds again only once the app is in front.
      if (letGo) leave() else main.postDelayed(untold, PATIENCE_MS)
    }

    private fun leave() {
      end()
      sendEvent("left")
    }

    /** Nothing more is told of it. */
    fun end() {
      if (page === this) page = null
      listOf(unanswered, unseen, untold).forEach(main::removeCallbacks)
      browser?.let { context.applicationContext.unbindService(it) }
      browser = null
      promise?.reject(Replaced())
      promise = null
    }
  }
}
