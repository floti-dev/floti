package dev.floti.microphone

import expo.modules.kotlin.exception.CodedException
import expo.modules.kotlin.exception.Exceptions
import expo.modules.kotlin.functions.Coroutine
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition

internal class NotOpened : CodedException("ERR_MICROPHONE", "The microphone could not be opened", null)

class MicrophoneModule : Module() {
  private val listenings = Listenings()

  override fun definition() = ModuleDefinition {
    Name("FlotiMicrophone")

    AsyncFunction("open") {
      val context = appContext.reactContext ?: throw Exceptions.ReactContextLost()
      listenings.open { Listening(context) }
    }

    AsyncFunction("next") Coroutine { number: Int ->
      listenings.find(number)?.next().also { if (it == null) listenings.forget(number) }
    }

    Function("close") { number: Int -> listenings.find(number)?.close() }

    // Also as the phone is locked.
    OnActivityEntersBackground { listenings.behind(true) }

    OnActivityEntersForeground { listenings.behind(false) }

    // Also as the JavaScript is loaded again.
    OnDestroy { listenings.end() }
  }
}

/**
 * The one that listens, by its number, until all it heard was taken. One that
 * is still being opened as all is to stop is closed as soon as it is open.
 */
private class Listenings {
  private var listening: Pair<Int, Listening>? = null
  private var last = 0
  private var isBehind = false
  private var isEnded = false

  fun open(make: () -> Listening): Int {
    val number = synchronized(this) {
      if (isEnded) throw NotOpened()
      listening?.second?.close()
      listening = null
      ++last
    }
    // Not under the lock: whoever stops all does not wait for it.
    val made = make()
    val isWanted = synchronized(this) {
      val isLast = number == last && !isEnded
      if (isLast) listening = number to made
      isLast && !isBehind
    }
    if (!isWanted) made.close()
    return number
  }

  @Synchronized fun find(number: Int): Listening? = listening?.takeIf { it.first == number }?.second

  @Synchronized fun forget(number: Int) {
    if (listening?.first == number) listening = null
  }

  @Synchronized fun behind(isBehind: Boolean) {
    this.isBehind = isBehind
    if (isBehind) listening?.second?.close()
  }

  /** Nobody is left to take what was heard. */
  @Synchronized fun end() {
    isEnded = true
    listening?.second?.close()
    listening = null
  }
}
