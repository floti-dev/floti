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

private const val HEAD = 176
private const val ROW = 16
private const val CELL = 20
private const val EMPTY = 1
private const val ALTERNATE = 1
private const val ALTERNATE_SCROLL = 1 shl 1
private const val MOUSE = 1 shl 2

/** The first and the last cell that are selected. */
internal data class Selected(val from: Long, val fromCol: Int, val to: Long, val toCol: Int)

/** Rows the core gave, laid out as `crates/mobile-core/include/floti_terminal.h` says. */
internal open class Rows {
  protected var bytes: ByteBuffer = ByteBuffer.allocateDirect(HEAD).order(ByteOrder.nativeOrder())
    private set
  var top = 0L
    protected set
  var count = 0
    protected set
  var cols = 0
    protected set

  /** The colour behind everything, which no row draws. */
  var ground = 0
    protected set

  /** What is selected of the text these are of. */
  var selected: Selected? = null
    protected set

  protected fun readSelected() {
    selected = if (bytes.getInt(144) == 0) null
    else Selected(bytes.getLong(160), bytes.getInt(148), bytes.getLong(168), bytes.getInt(152))
  }

  /** What a row says, without the blanks at its end. */
  fun said(line: Long): String {
    if (!isThere(line)) return ""
    val row = cells(line)
    val text = StringBuilder(cols)
    for (col in 0 until cols) {
      val at = row + col * NEXT
      val flags = flags(at)
      if (flags and SPACER != 0) continue
      if (flags and JOINED != 0) text.append(text(at)) else text.appendCodePoint(code(at))
    }
    return text.trimEnd().toString()
  }

  /** Has `read` write to a buffer with room for all of it. */
  protected fun take(read: (ByteBuffer) -> Int) {
    var took = read(bytes)
    while (took > bytes.capacity()) {
      bytes = ByteBuffer.allocateDirect(took + took / 4).order(ByteOrder.nativeOrder())
      took = read(bytes)
    }
  }

  fun has(from: Long, to: Long) = from >= top && to <= top + count

  fun isThere(line: Long) = bytes.getInt(HEAD + (line - top).toInt() * ROW + 8) and EMPTY == 0

  /** Another when the row looks different. */
  fun hash(line: Long) = bytes.getLong(HEAD + (line - top).toInt() * ROW)

  /** Where a row's cells begin. The next cell is [NEXT] on. */
  fun cells(line: Long) = HEAD + count * ROW + (line - top).toInt() * cols * CELL

  fun code(cell: Int) = bytes.getInt(cell)

  fun front(cell: Int) = bytes.getInt(cell + 4)

  fun back(cell: Int) = bytes.getInt(cell + 8)

  fun line(cell: Int) = bytes.getInt(cell + 12)

  fun flags(cell: Int) = bytes.getShort(cell + 16).toInt()

  /** The text of a cell that is [JOINED]. */
  fun text(cell: Int): String {
    val units = HEAD + count * (ROW + cols * CELL) + code(cell) * 2
    return String(CharArray(bytes.getShort(cell + 18).toInt()) { bytes.getShort(units + it * 2).toInt().toChar() })
  }

  companion object {
    const val NEXT = CELL

    /** 0 none, 1 plain, 2 double, 3 curled, 4 dotted, 5 dashed. */
    fun underlineOf(flags: Int) = flags ushr UNDERLINE_SHIFT and 7
  }
}

/** A window of the terminal's lines, and what there is to know of its screen. */
internal class Frame : Rows() {
  var lines: Lines? = null
    private set
  var cursorLine = 0L
    private set
  var cursorCol = 0
    private set
  var cursorShape = 0
    private set
  var cursorColour = 0
    private set

  /** Whether a full-screen program takes the wheel. */
  var wheels = false
    private set

  /** Reads `count` rows from line `from` on. */
  fun read(view: Long, from: Long, count: Int) {
    take { Core.read(view, from, count, it) }
    ground = bytes.getInt(80)
    readSelected()
    if (bytes.getInt(92) == 0) {
      lines = null
      this.count = 0
      return
    }
    top = bytes.getLong(8)
    this.count = bytes.getInt(64)
    cols = bytes.getInt(56)
    cursorLine = bytes.getLong(32)
    cursorCol = bytes.getInt(68)
    cursorShape = bytes.getInt(72)
    cursorColour = bytes.getInt(84)
    val modes = bytes.getInt(76)
    wheels = modes and ALTERNATE != 0 && modes and (MOUSE or ALTERNATE_SCROLL) != 0
    lines = Lines(
      first = bytes.getLong(16),
      screen = bytes.getLong(24),
      end = bytes.getLong(40),
      epoch = bytes.getLong(48),
      cols = cols,
      rows = bytes.getInt(60),
      alternate = modes and ALTERNATE != 0,
      stood = bytes.getLong(96).takeIf { it != Long.MIN_VALUE }
    )
  }
}

/**
 * The rows of a full-screen program's text, where a finger has it. They are
 * drawn in place of those of its screen, which stands somewhere else then.
 */
internal class Scrolled : Rows() {
  /** The rows of the screen they take the place of, or null at rest. */
  var region: IntRange? = null
    private set

  /** How much of the first is out of view. */
  var part = 0.0
    private set

  /** Whether another frame is to follow by itself. */
  var moves = false
    private set

  /** Steps of the wheel for the app to send, more than 0 for what is older. */
  var steps = 0
    private set

  /** The cells the program lays over the first and over the last of them. */
  var overFirst = 0 to 0
    private set
  var overLast = 0 to 0
    private set

  /** Goes on with what moves, over a screen with this `ground`. */
  fun read(view: Long, ground: Int) {
    this.ground = ground
    take { Core.scrolled(view, it) }
    readSelected()
    val scrolls = bytes.getInt(120)
    moves = scrolls and 2 != 0
    steps = bytes.getInt(124)
    if (scrolls and 1 == 0) {
      region = null
      return
    }
    top = bytes.getLong(8)
    count = bytes.getInt(64)
    cols = bytes.getInt(56)
    part = bytes.getDouble(104)
    region = bytes.getInt(112) until bytes.getInt(116)
    overFirst = bytes.getInt(128) to bytes.getInt(132)
    overLast = bytes.getInt(136) to bytes.getInt(140)
  }

  fun clear() {
    region = null
    selected = null
    moves = false
    steps = 0
  }
}
