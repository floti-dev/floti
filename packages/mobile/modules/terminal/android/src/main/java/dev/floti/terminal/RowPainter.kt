package dev.floti.terminal

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Typeface
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** How large text is, in pixels. A cell is as wide as the font has it, and whole pixels high. */
internal class Cell(val text: Float, val width: Float, font: Paint.FontMetrics) {
  val height: Int = ceil(font.descent - font.ascent + font.leading).toInt()
  val baseline: Int = (-font.ascent).roundToInt()

  /** A thin line's thickness. */
  val thin: Int = max(1, (text / 14f).roundToInt())

  /** Where a column begins. Grounds and lines meet there, so it is a whole pixel. */
  fun left(col: Int): Int = (col * width).roundToInt()
}

/**
 * Draws a row with its corner at 0, 0: the grounds, then the text in runs of
 * one look, then the lines under and through it. Runs and fitting what the
 * phone's own fonts draw into its cells are as in Okena (`third-party/okena.txt`).
 */
internal class RowPainter(private val fonts: Fonts) {
  private val regular = textPaint(fonts.regular)
  private val bold = textPaint(fonts.bold)
  private val fill = Paint()
  private val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
  private val path = Path()
  private val rect = Boxes.Rect { left, top, right, bottom -> box(left, top, right, bottom) }
  private lateinit var canvas: Canvas
  private var boxLeft = 0
  private var run = CharArray(256)

  /** The width of a cell for each pixel of text size. */
  val advance: Float = regular.run {
    textSize = 100f
    measureText("M") / 100f
  }

  fun cell(text: Float): Cell {
    regular.textSize = text
    bold.textSize = text
    return Cell(text, text * advance, regular.fontMetrics)
  }

  /** Draws the row of `cols` cells from `row` on in `frame`. */
  fun draw(canvas: Canvas, frame: Frame, row: Int, cols: Int, cell: Cell) {
    this.canvas = canvas
    grounds(frame, row, cols, cell)
    text(frame, row, cols, cell)
    lines(frame, row, cols, cell)
  }

  private fun grounds(frame: Frame, row: Int, cols: Int, cell: Cell) {
    var col = 0
    while (col < cols) {
      val colour = frame.back(row + col * Frame.NEXT)
      val from = col++
      while (col < cols && frame.back(row + col * Frame.NEXT) == colour) col++
      if (colour == frame.ground) continue
      fill.color = colour
      canvas.drawRect(cell.left(from).toFloat(), 0f, cell.left(col).toFloat(), cell.height.toFloat(), fill)
    }
  }

  private fun text(frame: Frame, row: Int, cols: Int, cell: Cell) {
    var col = 0
    while (col < cols) {
      val at = row + col * Frame.NEXT
      val flags = frame.flags(at)
      val code = frame.code(at)
      if (flags and SPACER != 0 || (flags and JOINED == 0 && code == SPACE)) {
        col++
        continue
      }
      if (Pictures.mayBegin(if (flags and JOINED != 0) frame.text(at).codePointAt(0) else code)) {
        val picture = picture(frame, row, cols, col)
        if (picture != null) {
          centred(picture.text, flags, frame.front(at), cell, col, 2)
          col += picture.cells
          continue
        }
      }
      if (flags and ALONE != 0 || !fonts.has(drawnAs(code))) {
        val wide = flags and WIDE != 0
        alone(frame, at, flags, code, cell, col, if (wide) 2 else 1)
        col += if (wide) 2 else 1
        continue
      }
      val front = frame.front(at)
      if (Boxes.has(code)) {
        boxed(code, front, cell, col)
        col++
        continue
      }
      col += run(frame, row, cols, col, front, flags and LOOK, cell)
    }
  }

  /** Draws what looks like the cell at `from` and follows it, and answers how many cells that was. */
  private fun run(frame: Frame, row: Int, cols: Int, from: Int, front: Int, look: Int, cell: Cell): Int {
    if (run.size < cols * 2) run = CharArray(cols * 2)
    var (length, drawn) = 0 to 0
    var col = from
    while (col < cols) {
      val at = row + col * Frame.NEXT
      val flags = frame.flags(at)
      val code = frame.code(at)
      if (flags and (ALONE or SPACER) != 0) break
      if (code == SPACE) {
        run[length++] = ' '
      } else {
        if (Boxes.has(code) || frame.front(at) != front || flags and LOOK != look || !fonts.has(drawnAs(code))) break
        length += Character.toChars(drawnAs(code), run, length)
        drawn = length
      }
      col++
    }
    val paint = paint(look, front)
    canvas.drawText(run, 0, drawn, from * cell.width, cell.baseline.toFloat(), paint)
    return col - from
  }

  /** The picture of several that begins at `col`, where the phone has one for it. */
  private fun picture(frame: Frame, row: Int, cols: Int, col: Int): Pictures.Joined? {
    val picture = Pictures.joined(col) {
      if (it >= cols) return@joined null
      val at = row + it * Frame.NEXT
      val flags = frame.flags(at)
      if (flags and SPACER != 0) "" else if (flags and JOINED != 0) frame.text(at) else String(Character.toChars(frame.code(at)))
    }
    return picture?.takeIf { regular.hasGlyph(it.text) }
  }

  /** One character that is not of the terminal's font, or has marks on it, in the middle of its cells. */
  private fun alone(frame: Frame, at: Int, flags: Int, code: Int, cell: Cell, col: Int, span: Int) {
    var text = if (flags and JOINED != 0) frame.text(at) else String(Character.toChars(code))
    // It joins two pictures that are in cells of their own here.
    text = text.removeSuffix("\u200d")
    // The phone would draw a picture of two cells for a symbol of one.
    if (span == 1 && text.codePointAt(0) >= SYMBOLS && !text.endsWith(AS_PICTURE)) text += AS_TEXT
    centred(text, flags, frame.front(at), cell, col, span)
  }

  /** `text` in the middle of the `span` cells from `col` on, and no wider. */
  private fun centred(text: String, flags: Int, front: Int, cell: Cell, col: Int, span: Int) {
    val paint = paint(flags and LOOK, front)
    val room = span * cell.width
    val width = paint.measureText(text)
    if (width <= 0f) return
    val scale = min(1f, room / width)
    canvas.save()
    canvas.translate(col * cell.width + (room - width * scale) / 2, cell.height / 2f)
    canvas.scale(scale, scale)
    canvas.drawText(text, 0f, cell.baseline - cell.height / 2f, paint)
    canvas.restore()
  }

  /** The cursor's cell with its ground and its text changed about. */
  fun under(canvas: Canvas, frame: Frame, cell: Cell, cursor: Paint) {
    this.canvas = canvas
    val lines = frame.lines ?: return
    val (line, col) = frame.cursorLine to frame.cursorCol
    if (!frame.has(line, line + 1) || col >= lines.cols) return
    val at = frame.cells(line) + col * Frame.NEXT
    val flags = frame.flags(at)
    val span = if (flags and WIDE != 0) 2 else 1
    canvas.drawRect(cell.left(col).toFloat(), 0f, cell.left(col + span).toFloat(), cell.height.toFloat(), cursor)
    val code = frame.code(at)
    if (flags and JOINED != 0) centred(frame.text(at), flags, frame.back(at), cell, col, span)
    else if (code != SPACE) centred(String(Character.toChars(drawnAs(code))), flags, frame.back(at), cell, col, span)
  }

  /** What the keyboard composes, underlined over the row from the cursor on. It is kept inside the row. */
  fun composing(canvas: Canvas, text: String, frame: Frame, top: Float, cell: Cell) {
    val lines = frame.lines ?: return
    val paint = paint(0, frame.cursorColour)
    val width = paint.measureText(text)
    val left = max(0f, min(frame.cursorCol * cell.width, lines.cols * cell.width - width))
    fill.color = frame.ground
    canvas.drawRect(left, top, left + width, top + cell.height, fill)
    canvas.drawText(text, left, top + cell.baseline, paint)
    fill.color = frame.cursorColour
    canvas.drawRect(left, top + cell.height - cell.thin, left + width, top + cell.height, fill)
    // The cursor stands after it.
    canvas.drawRect(left + width, top, left + width + 2 * cell.thin, top + cell.height, fill)
  }

  private fun boxed(code: Int, front: Int, cell: Cell, col: Int) {
    boxLeft = cell.left(col)
    val width = cell.left(col + 1) - boxLeft
    if (Boxes.isCurve(code)) {
      curve(code, front, cell, width)
      return
    }
    fill.color = front
    fill.alpha = (Boxes.shade(code) * 255).roundToInt()
    Boxes.draw(code, width, cell.height, cell.thin, rect)
    fill.alpha = 255
  }

  private fun box(left: Int, top: Int, right: Int, bottom: Int) {
    canvas.drawRect((boxLeft + left).toFloat(), top.toFloat(), (boxLeft + right).toFloat(), bottom.toFloat(), fill)
  }

  /** ╭╮╯╰ and ╱╲╳. */
  private fun curve(code: Int, front: Int, cell: Cell, width: Int) {
    val (left, height, thin) = Triple(boxLeft.toFloat(), cell.height.toFloat(), cell.thin.toFloat())
    stroke.color = front
    stroke.strokeWidth = thin
    if (code >= 0x2571) {
      if (code != 0x2572) canvas.drawLine(left, height, left + width, 0f, stroke)
      if (code != 0x2571) canvas.drawLine(left, 0f, left + width, height, stroke)
      return
    }
    val (toRight, down) = Boxes.corner(code)
    val x = left + Boxes.middle(width, cell.thin) + thin / 2
    val y = Boxes.middle(cell.height, cell.thin) + thin / 2
    val radius = min(width, cell.height) / 2f
    path.rewind()
    path.moveTo(x, if (down) height else 0f)
    path.lineTo(x, if (down) y + radius else y - radius)
    path.quadTo(x, y, if (toRight) x + radius else x - radius, y)
    path.lineTo(if (toRight) left + width else left, y)
    canvas.drawPath(path, stroke)
  }

  private fun lines(frame: Frame, row: Int, cols: Int, cell: Cell) {
    var col = 0
    while (col < cols) {
      val at = row + col * Frame.NEXT
      val flags = frame.flags(at) and LINES
      val from = col++
      if (flags == 0) continue
      val (front, colour) = frame.front(at) to frame.line(at)
      while (col < cols) {
        val next = row + col * Frame.NEXT
        if (frame.flags(next) and LINES != flags || frame.front(next) != front || frame.line(next) != colour) break
        col++
      }
      val (left, right) = cell.left(from).toFloat() to cell.left(col).toFloat()
      if (flags and STRIKE != 0) {
        fill.color = front
        val y = cell.baseline - (cell.baseline * 0.3f).roundToInt()
        canvas.drawRect(left, y.toFloat(), right, (y + cell.thin).toFloat(), fill)
      }
      fill.color = colour
      underline(Frame.underlineOf(flags), left, right, cell)
    }
  }

  private fun underline(kind: Int, left: Float, right: Float, cell: Cell) {
    val thin = cell.thin.toFloat()
    val y = min(cell.baseline + 2 * cell.thin, cell.height - cell.thin).toFloat()
    when (kind) {
      0 -> {}
      2 -> {
        canvas.drawRect(left, y, right, y + thin, fill)
        canvas.drawRect(left, y - 2 * thin, right, y - thin, fill)
      }
      3 -> {
        stroke.color = fill.color
        stroke.strokeWidth = thin
        path.rewind()
        path.moveTo(left, y)
        // Two waves to a cell.
        val waves = 2 * max(1, ((right - left) / cell.width).roundToInt())
        val wave = (right - left) / waves
        for (each in 0 until waves) {
          val x = left + each * wave
          path.quadTo(x + wave / 2, if (each % 2 == 0) y - 2 * thin else y + 2 * thin, x + wave, y)
        }
        canvas.drawPath(path, stroke)
      }
      4, 5 -> {
        val dash = if (kind == 4) thin else cell.width / 2
        var x = left
        while (x < right) {
          canvas.drawRect(x, y, min(x + dash, right), y + thin, fill)
          x += 2 * dash
        }
      }
      else -> canvas.drawRect(left, y, right, y + thin, fill)
    }
  }

  private fun paint(look: Int, colour: Int): Paint {
    val paint = if (look and BOLD != 0) bold else regular
    paint.color = colour
    paint.textSkewX = if (look and ITALIC != 0) SLANT else 0f
    return paint
  }

  private companion object {
    const val SPACE = 0x20
    const val LOOK = BOLD or ITALIC

    /** What is drawn by itself, whatever the font has. */
    const val ALONE = WIDE or JOINED
    const val LINES = STRIKE or (7 shl 6)
    const val SLANT = -0.2f

    /** From here on the phone may have a picture for a character. */
    const val SYMBOLS = 0x2190
    const val AS_TEXT = "\ufe0e"
    const val AS_PICTURE = "\ufe0f"

    /** What the font has for the marks of Claude Code that it lacks: the phone has them as pictures, or not at all. */
    fun drawnAs(code: Int) = when (code) {
      0x23bf -> 0x2514 // ⎿ └
      0x23fa -> 0x25cf // ⏺ ●
      0x23f5 -> 0x25b6 // ⏵ ▶
      else -> code
    }

    /** Where the font says, at any size: no hinting, and no letters drawn as one. */
    fun textPaint(font: Typeface) = Paint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG or Paint.LINEAR_TEXT_FLAG).apply {
      typeface = font
      fontFeatureSettings = "'calt' 0, 'liga' 0"
    }
  }
}
