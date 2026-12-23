package dev.floti.watch

import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.core.content.ContextCompat
import java.util.concurrent.Executors

/**
 * The switch, the app being in front or not, and the service, brought
 * together: the service runs while the switch is on and the app is behind.
 * Everything here but what [work] does is on the main thread.
 */
@SuppressLint("StaticFieldLeak") // The application's context, which lasts as long.
internal object Watching {
  private lateinit var app: Context
  private lateinit var shown: Shown
  private lateinit var kept: Kept
  private val main = Handler(Looper.getMainLooper())
  /** The keystore and the disk, one thing after another. */
  private val work = Executors.newSingleThreadExecutor()
  private var started = false
  /** The core has what is kept. Only [work] has it. */
  private var planned = false
  private var front = false
  private var service: WatchService? = null
  private var text = "Reconnecting"
  /** Told when the switch was turned off outside the app. */
  @Volatile var changed: () -> Unit = {}

  /** Called as the process starts, for whatever it was started. */
  fun begin(context: Context) {
    app = context.applicationContext
    shown = Shown(app)
    kept = Kept(app)
  }

  val on: Boolean get() = kept.on
  val notifications: Boolean get() = shown.allowed
  private val runs: Boolean get() = !front && kept.on && kept.hasHosts && shown.allowed

  /** The app came to the front or went behind. */
  fun moved(toFront: Boolean) {
    front = toFront
    ready()
    Core.front(front)
    if (!front) return start()
    service?.leave()
    Alarm.cancel(app)
  }

  /** Has the core running, with what it is to watch. */
  private fun ready() {
    if (started) return
    started = true
    Core.start(Phone(app, shown), kept.marks)
    readPlan()
  }

  /**
   * Gives the core what is kept, where it has not got it. The keystore may
   * refuse for a while, so it is tried again at each tick, and the app hands
   * it over anew when it starts.
   */
  private fun readPlan() =
    work.execute {
      if (planned || !kept.on) return@execute
      runCatching { check(Core.plan(kept.load())) }
        .onSuccess { planned = true }
        .onFailure { Log.w(TAG, "could not read what to watch: ${it.javaClass.simpleName}") }
    }

  /** Starts the service, where it is to run and does not. */
  fun start() {
    if (!runs || service != null) return
    runCatching { ContextCompat.startForegroundService(app, Intent(app, WatchService::class.java)) }
      .onFailure {
        Log.w(TAG, "could not start the service: ${it.javaClass.simpleName}")
        // The alarm tries again: the system lets one start it at times it lets nothing else.
        Alarm.set(app)
      }
  }

  /** The service was started. False when it is to stop again: what it is for may be over by now. */
  fun entered(entered: WatchService): Boolean {
    if (!runs) return false
    service = entered
    ready()
    Core.front(false)
    return true
  }

  fun left(left: WatchService) {
    if (service === left) service = null
  }

  /** The alarm rang. */
  fun tick() {
    if (service == null) return start()
    readPlan()
    Core.tick()
    Alarm.set(app)
  }

  fun entry() = shown.standing(text)

  fun standing(now: String) {
    main.post {
      text = now
      if (service != null) shown.restand(now)
    }
  }

  /** Turns it on with `plan`, or gives it another. Not on the main thread. */
  fun watch(plan: String) {
    work.submit {
      kept.save(plan)
      check(Core.plan(plan)) { "the core cannot read it" }
      planned = true
    }.get()
  }

  /** Turns it off. */
  fun off(done: () -> Unit) {
    work.execute {
      forget()
      main.post {
        service?.leave()
        Alarm.cancel(app)
        done()
      }
    }
  }

  fun seen(host: String, session: Long) = main.post { if (started) Core.opened(host, session) }

  private fun forget() {
    kept.delete()
    planned = false
    Core.plan(null)
    shown.takeAllDown()
  }
}
