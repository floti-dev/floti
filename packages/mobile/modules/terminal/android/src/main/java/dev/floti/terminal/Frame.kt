package dev.floti.terminal

import java.nio.ByteBuffer
import java.nio.ByteOrder

/** What a cell's flags say. */
internal const val BOLD = 1
internal const val ITALIC = 1 shl 1
internal const val STRIKE = 1 shl 2
internal const val WIDE = 1 shl 3
internal const val SPACER = 1 shl 4
internal const val JOINED = 1 shl 5
private const val UNDERLINE_SHIFT = 6

private const val HEAD = 104
private const val ROW = 16
private const val CELL = 20
private const val EMPTY = 1
private const val ALTERNATE = 1
private const val ALTERNATE_SCROLL = 1 shl 1
private const val MOUSE = 1 shl 2

/** The rows the core last gave, laid out as `crates/mobile-core/include/floti_terminal.h` says. */
internal class Frame {
  private var bytes: ByteBuffer = room(HEAD)
  private var rows = 0

  var lines: Lines? = null
    private set
  var top = 0L
    private set
  var ground = 0
    private set
  var cursorLine = 0L
    private set
  var cursorCol = 0
    private set
  var cursorShape = 0
    private set
  var cursorColour = 0
    private set

  /** Whether the program takes the wheel, and whether as arrow keys. */
  var wheels = false
    private set
  var asArrows = false
    private set

  /** Reads `count` rows from line `from` on. */
  fun read(view: Long, from: Long, count: Int) {
    var took = Core.read(view, from, count, bytes)
    while (took > bytes.capacity()) {
      bytes = room(took + took / 4)
      took = Core.read(view, from, count, bytes)
    }
    ground = bytes.getInt(80)
    if (bytes.getInt(92) == 0) {
      lines = null
      rows = 0
      return
    }
    top = bytes.getLong(8)
    rows = bytes.getInt(64)
    cursorLine = bytes.getLong(32)
    cursorCol = bytes.getInt(68)
    cursorShape = bytes.getInt(72)
    cursorColour = bytes.getInt(84)
    val modes = bytes.getInt(76)
    val takesMouse = modes and MOUSE != 0
    asArrows = !takesMouse && modes and ALTERNATE_SCROLL != 0
    wheels = modes and ALTERNATE != 0 && (takesMouse || asArrows)
    lines = Lines(
      first = bytes.getLong(16),
      screen = bytes.getLong(24),
      end = bytes.getLong(40),
      epoch = bytes.getLong(48),
      cols = bytes.getInt(56),
      rows = bytes.getInt(60),
      alternate = modes and ALTERNATE != 0,
      stood = bytes.getLong(96).takeIf { it != Long.MIN_VALUE }
    )
  }

  /** The hashes of a full-screen program's rows, or null when not all of them were read. */
  fun screen(): LongArray? {
    val lines = lines?.takeIf { it.alternate && has(it.screen, it.screen + it.rows) } ?: return null
    return LongArray(lines.rows) { hash(lines.screen + it) }
  }

  fun has(from: Long, to: Long) = from >= top && to <= top + rows

  fun isThere(line: Long) = bytes.getInt(HEAD + (line - top).toInt() * ROW + 8) and EMPTY == 0

  /** Another when the row looks different. */
  fun hash(line: Long) = bytes.getLong(HEAD + (line - top).toInt() * ROW)

  /** Where a row's cells begin. The next cell is [NEXT] on. */
  fun cells(line: Long) = HEAD + rows * ROW + (line - top).toInt() * (lines?.cols ?: 0) * CELL

  fun code(cell: Int) = bytes.getInt(cell)

  fun front(cell: Int) = bytes.getInt(cell + 4)

  fun back(cell: Int) = bytes.getInt(cell + 8)

  fun line(cell: Int) = bytes.getInt(cell + 12)

  fun flags(cell: Int) = bytes.getShort(cell + 16).toInt()

  /** The text of a cell that is [JOINED]. */
  fun text(cell: Int): String {
    val units = HEAD + rows * (ROW + (lines?.cols ?: 0) * CELL) + code(cell) * 2
    return String(CharArray(bytes.getShort(cell + 18).toInt()) { bytes.getShort(units + it * 2).toInt().toChar() })
  }

  companion object {
    const val NEXT = CELL

    /** 0 none, 1 plain, 2 double, 3 curled, 4 dotted, 5 dashed. */
    fun underlineOf(flags: Int) = flags ushr UNDERLINE_SHIFT and 7

    private fun room(bytes: Int): ByteBuffer = ByteBuffer.allocateDirect(bytes).order(ByteOrder.nativeOrder())
  }
}
