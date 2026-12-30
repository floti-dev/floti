package dev.floti.microphone

import expo.modules.kotlin.exception.CodedException
import expo.modules.kotlin.exception.Exceptions
import expo.modules.kotlin.functions.Coroutine
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition
import java.util.concurrent.ConcurrentHashMap

internal class NotOpened : CodedException("ERR_MICROPHONE", "The microphone could not be opened", null)

class MicrophoneModule : Module() {
  /** Each until all it heard was taken. */
  private val listenings = ConcurrentHashMap<Int, Listening>()
  private var last = 0

  @Volatile private var isBehind = false

  override fun definition() = ModuleDefinition {
    Name("FlotiMicrophone")

    AsyncFunction("open") {
      closeAll()
      val context = appContext.reactContext ?: throw Exceptions.ReactContextLost()
      val listening = Listening(context)
      listenings[++last] = listening
      // The app went behind as it was opened.
      if (isBehind) listening.close()
      last
    }

    AsyncFunction("next") Coroutine { number: Int ->
      listenings[number]?.next().also { if (it == null) listenings.remove(number) }
    }

    Function("close") { number: Int -> listenings[number]?.close() }

    // Also as the phone is locked.
    OnActivityEntersBackground {
      isBehind = true
      closeAll()
    }

    OnActivityEntersForeground { isBehind = false }

    OnDestroy { closeAll() }
  }

  private fun closeAll() = listenings.values.forEach(Listening::close)
}
