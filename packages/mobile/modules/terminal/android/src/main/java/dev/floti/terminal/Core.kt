package dev.floti.terminal

import androidx.annotation.Keep
import java.nio.ByteBuffer

/** Told on any thread that there is something new to read. */
@Keep
internal fun interface Woken {
  fun wake()
}

/** The terminals the core keeps (`crates/mobile-core/src/terminal/android.rs`). A view's number is used by one thread. */
@Keep
internal object Core {
  init {
    System.loadLibrary("floti_mobile_core")
  }

  /** `kind` is 0 for a session and 1 for a plain terminal. */
  @JvmStatic
  external fun open(host: String, kind: Int, id: Long, woken: Woken): Long

  /** Answers how many bytes the frame takes. One there is no room for in `into` was not read. */
  @JvmStatic
  external fun read(view: Long, top: Long, rows: Int, into: ByteBuffer): Int

  /** Says which line is at the top of a view that is scrolled up. An `epoch` of 0 is one that goes with the end. */
  @JvmStatic
  external fun stand(view: Long, epoch: Long, line: Long)

  @JvmStatic
  external fun close(view: Long)
}
