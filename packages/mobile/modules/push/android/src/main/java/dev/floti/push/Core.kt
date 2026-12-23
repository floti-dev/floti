package dev.floti.push

import androidx.annotation.Keep

/**
 * What the app's core does for a notification (`crates/mobile-core/src/android.rs`),
 * in the library JavaScript loads. What crosses is JSON in UTF-8, but for keys
 * and messages. No JavaScript has a part in it.
 */
@Keep
internal object Core {
  init {
    System.loadLibrary("floti_mobile_core")
  }

  /** A new pair for messages alone, 32 bytes each: its private half, then its public one. */
  @JvmStatic external fun newKey(): ByteArray?

  /**
   * Opens a message and says what to do (`push::Told`), or null for nothing. `marks` is a file of the core's own,
   * `front` whether the app is on the screen, and `page` the session it shows, `host/session`, or empty.
   */
  @JvmStatic
  external fun open(sealed: ByteArray, kept: ByteArray, marks: String, front: Boolean, page: String): ByteArray?

  /** Carries a `push::Ask` to a host and answers the `push::Outcome`. It waits, for up to 45 s. */
  @JvmStatic external fun send(signer: Signer, kept: ByteArray, host: String, ask: ByteArray): ByteArray?
}
