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

  /** A finger is on a full-screen program that takes the wheel, over the cell at `col` and `row`, from 1. */
  @JvmStatic
  external fun hold(view: Long, col: Int, row: Int)

  /**
   * Moves the program's text by `by` rows, down for more than 0. A fling has
   * `rest` to go after that. Answers how much of it there is no text for.
   */
  @JvmStatic
  external fun go(view: Long, by: Double, rest: Double): Double

  @JvmStatic
  external fun release(view: Long)

  /** Shows the program's own screen from here on. */
  @JvmStatic
  external fun leave(view: Long)

  /** Goes on with what moves, and reads the rows that scroll as [read] does. */
  @JvmStatic
  external fun scrolled(view: Long, into: ByteBuffer): Int

  /** What nobody coloured, in every terminal: the ground, the text and the cursor, as ARGB. */
  @JvmStatic
  external fun look(ground: Int, text: Int, cursor: Int)

  @JvmStatic
  external fun close(view: Long)
}
