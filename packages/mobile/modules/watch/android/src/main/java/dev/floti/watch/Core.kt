package dev.floti.watch

import androidx.annotation.Keep

/**
 * The watch in the app's core (`crates/mobile-core/src/android.rs`), in the
 * library JavaScript loads: one process has one of it, whoever loads it first.
 */
@Keep
internal object Core {
  init {
    System.loadLibrary("floti_mobile_core")
  }

  /** Once in a process, before anything else here. */
  @JvmStatic external fun start(phone: Phone, marks: String)

  /** What to watch, or null with the switch off. False for one that cannot be read. */
  @JvmStatic external fun plan(plan: String?): Boolean

  @JvmStatic external fun front(front: Boolean)

  @JvmStatic external fun tick()

  @JvmStatic external fun network(connected: Boolean)

  @JvmStatic external fun opened(host: String, session: Long)
}
