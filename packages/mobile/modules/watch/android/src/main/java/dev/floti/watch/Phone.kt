package dev.floti.watch

import android.content.Context
import android.os.PowerManager
import android.util.Log
import androidx.annotation.Keep
import java.security.KeyStore
import java.security.PrivateKey
import java.security.Signature

internal const val TAG = "FlotiWatch"

/** The longest the phone is held awake for one thing, whatever becomes of it: a connection has 30 s to be made. */
private const val LONGEST_AWAKE = 40_000L

/** The phone's SSH key, which the app's `ssh-key` module makes. */
private const val SSH_KEY = "floti-ssh"

/** What the core has of the phone. It is called on the core's own threads, and what goes wrong here ends nothing there. */
@Keep
internal class Phone(private val app: Context, private val shown: Shown) {
  private val wake =
    app.getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "floti:watch").apply {
      setReferenceCounted(false)
    }

  fun post(host: String, session: Long, needsYou: Boolean, alert: Boolean, title: String, body: String, computer: String) =
    trying("post") { shown.post(host, session, needsYou, alert, title, body, computer) }

  fun takeDown(host: String, session: Long) = trying("take down") { shown.takeDown(host, session) }

  fun standing(text: String) = trying("update the entry") { Watching.standing(text) }

  fun awake(awake: Boolean) =
    trying("keep the phone awake") {
      if (awake) wake.acquire(LONGEST_AWAKE) else if (wake.isHeld) wake.release()
    }

  /** ECDSA over the SHA-256 of `data`, in DER. The core is told of a failure. */
  fun sign(data: ByteArray): ByteArray {
    val keys = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
    val key = keys.getKey(SSH_KEY, null) as? PrivateKey ?: error("this phone has no SSH key")
    return Signature.getInstance("SHA256withECDSA").run {
      initSign(key)
      update(data)
      sign()
    }
  }

  private fun trying(what: String, act: () -> Unit) {
    // Its kind alone: a message may hold what was to be shown.
    runCatching(act).onFailure { Log.w(TAG, "could not $what: ${it.javaClass.simpleName}") }
  }
}
