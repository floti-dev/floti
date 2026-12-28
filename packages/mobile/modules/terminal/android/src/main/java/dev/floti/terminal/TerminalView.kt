package dev.floti.terminal

import android.annotation.SuppressLint
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.pm.ActivityInfo
import android.content.res.Configuration
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RenderNode
import android.os.Build
import android.view.GestureDetector
import android.view.HapticFeedbackConstants
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.VelocityTracker
import android.view.ViewConfiguration
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.widget.EdgeEffect
import android.widget.OverScroller
import android.widget.Toast
import androidx.annotation.RequiresApi
import androidx.core.view.ViewCompat
import expo.modules.kotlin.AppContext
import expo.modules.kotlin.records.Field
import expo.modules.kotlin.records.Record
import expo.modules.kotlin.viewevent.EventDispatcher
import expo.modules.kotlin.views.ExpoView
import java.lang.ref.WeakReference
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.roundToLong

class Terminal : Record {
  @Field val host: String = ""

  @Field val kind: String = "session"

  @Field val id: Long = 0
}

/** The room around the text, in dp. */
private const val EDGE = 6f

/** The least and the most a pinch makes of the text, in dp, and its steps. */
private const val LEAST = 6f
private const val MOST = 28f
private const val STEP = 0.25f

/** How far up or down a finger goes, in dp, before a page lets go of it (`SLOP` in src/session/Pager.tsx). */
private const val GIVEN = 14f

/** Rows read before and after those in view, so that a fling reads now and then and not for every line. */
private const val AROUND = 12L

/** How many terminals' places are remembered while the app runs. */
private const val PLACES = 32

/**
 * One of the core's terminals. It reads the rows in view, keeps each as drawn,
 * and draws one again only when it looks different, so that a scroll moves what
 * is there. The text of a full-screen program is moved in the core, which has
 * the program follow. What is typed goes to the app, which knows the session.
 * What is selected of it is the core's too, and the ends of that are moved here.
 * It turns with the phone while it is looked at, which the rest of the app does not.
 */
@SuppressLint("ViewConstructor")
class TerminalView(context: Context, appContext: AppContext) : ExpoView(context, appContext) {
  private val onRoom by EventDispatcher()
  private val onTextSize by EventDispatcher()
  private val onTyped by EventDispatcher()
  private val onPaste by EventDispatcher<Unit>()
  private val onWheel by EventDispatcher()
  private val onSelects by EventDispatcher()
  private val onLink by EventDispatcher()

  private val density = resources.displayMetrics.density
  private val edge = (EDGE * density).roundToInt()
  private val painter = RowPainter(Fonts.of(context))
  private val frame = Frame()
  private val scrolled = Scrolled()
  private val place = Place()
  private val drawn: Drawn? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) Drawn(painter) else null
  private val cursor = Paint()
  private val marks = Marks(this, { types }, ::chosen)
  private val reader = Reader(this, ::said)

  internal val keyboard = Keyboard(this, ::typed) { onPaste(Unit) }

  private var terminal: Terminal? = null
  private var view = 0L

  /** Whether there is something new to read. Told on any thread. */
  @Volatile private var isStale = true

  /** The size to read at, in dp, and whether the whole width is shown in place of it. */
  private var read = 12.5f
  private var isWhole = false
  private var cell = painter.cell(read * density)
  private var toldRoom = 0 to 0

  @Volatile
  var showing = false
    set(value) {
      field = value
      // The focus it gives up would come back to it, and the keyboard with it.
      if (value) canFocus(true)
      turns(value)
      if (value) {
        invalidate()
        if (types) keyboard.ready()
      } else {
        stop()
        unselect()
        keyboard.close()
        canFocus(false)
      }
    }

  private fun canFocus(can: Boolean) {
    isFocusable = can
    isFocusableInTouchMode = can
  }

  /** Whether it can be typed into. */
  var types = false
    set(value) {
      field = value
      if (!value) keyboard.close()
      else if (showing) keyboard.ready()
    }

  /** How much of its foot is covered, in pixels, by the keyboard and the keys on it. */
  private var covered = 0

  /** How much is once nothing moves, in dp. */
  var rests = 0f
    set(value) {
      field = value
      tellRoom()
      // Whether it is typed in is seen on the cursor.
      invalidate()
    }

  var fits = false
    set(value) {
      field = value
      if (value) isWhole = false
      resize()
    }

  init {
    setWillNotDraw(false)
    // Its own cursor says that it is typed in.
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) defaultFocusHighlightEnabled = false
    contentDescription = "Terminal"
    ViewCompat.setAccessibilityDelegate(this, reader)
    place.cells(cell.width.toDouble(), cell.height.toDouble(), 0.0, 0.0)
  }

  fun open(which: Terminal) {
    if (view != 0L) return
    terminal = which
    kept[nameOf(which)]?.let {
      place.resume(it)
      isWhole = it.whole
    }
    view = Core.open(which.host, if (which.kind == "plain") 1 else 0, which.id) {
      isStale = true
      if (showing) postInvalidateOnAnimation()
    }
    invalidate()
  }

  fun readAt(size: Float) {
    if (pinching) return
    read = size.coerceIn(LEAST, MOST)
    resize()
    tellRoom()
  }

  /** The app let go of it. */
  fun end() {
    unselect()
    turns(false)
    keep()
    val open = view
    view = 0L
    if (open != 0L) Core.close(open)
  }

  private fun keep() {
    val which = terminal ?: return
    val now = place.kept(isWhole) ?: return
    kept.remove(nameOf(which))
    kept[nameOf(which)] = now
    if (kept.size > PLACES) kept.remove(kept.keys.first())
  }

  // ---- size

  private val roomWide get() = width - 2 * edge
  private val roomHigh get() = height - 2 * edge

  /** The room over what covers its foot. */
  private fun fill() = place.room(roomWide, roomHigh - covered)

  fun cover(foot: Float) {
    val now = (foot * density).roundToInt()
    if (now == covered) return
    covered = now
    fill()
    invalidate()
  }

  /** The text size, in dp, at which the whole width is in view. */
  private fun wholeSize(): Float {
    val cols = frame.lines?.cols ?: return read
    return roomWide * 0.9999f / cols / painter.advance / density
  }

  /** The smallest text a pinch makes. A screen laid out for the phone gets more in it, and any other has its whole width. */
  private fun leastSize(): Float = if (fits) LEAST else wholeSize().takeIf { it < read } ?: LEAST

  private fun resize(atX: Float = edge.toFloat(), atY: Float = edge.toFloat()) {
    if (roomWide <= 0) return
    val text = (if (isWhole) min(read, wholeSize()) else read) * density
    if (text == cell.text) return
    cell = painter.cell(text)
    place.cells(cell.width.toDouble(), cell.height.toDouble(), (atX - edge).toDouble(), (atY - edge).toDouble())
    drawn?.forget()
    invalidate()
  }

  override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
    super.onSizeChanged(w, h, oldw, oldh)
    fill()
    resize()
    tellRoom()
  }

  private fun tellRoom() {
    val at = painter.cell(read * density)
    // A program on the main screen keeps its size and slides. One that fills the screen would have its foot hidden.
    val foot = if (frame.lines?.alternate == true) (rests * density).roundToInt() else 0
    val room = (roomWide / at.width).toInt() to (roomHigh - foot) / at.height
    painter.cell(cell.text)
    if (room == toldRoom || room.first < 2 || room.second < 1) return
    toldRoom = room
    onRoom(mapOf("cols" to room.first, "rows" to room.second))
  }

  // ---- drawing

  /** Reads what is in view. What comes may move it, and then it is read again. */
  private fun readFrame() {
    if (view == 0L) return
    var fresh = isStale
    repeat(3) {
      if (!fresh && frame.lines != null && frame.has(place.from(), place.to())) return
      isStale = false
      fresh = false
      val screen = frame.lines?.takeIf { it.alternate }
      val from = min(place.from() - AROUND, screen?.screen ?: Long.MAX_VALUE)
      val to = max(place.to() + AROUND, screen?.let { it.screen + it.rows } ?: 0)
      frame.read(view, from, (to - from).toInt())
      val lines = frame.lines ?: return
      val cols = lines.cols
      place.show(lines, isHeld || selects)
      if (lines.alternate != wasAlternate) {
        wasAlternate = lines.alternate
        tellRoom()
      }
      if (cols != laidFor) {
        laidFor = cols
        drawn?.forget()
        resize()
      }
    }
  }

  /** The columns the rows were last drawn with. */
  private var laidFor = 0
  private var wasAlternate = false

  /** Where the core was last told that it stands. */
  private var toldPlace: Pair<Long, Long>? = null

  /** Tells the core what is at the top, which finds it again once the lines are numbered anew. */
  private fun tellPlace(lines: Lines) {
    if (view == 0L || lines.alternate) return
    val now = place.stands()?.let { lines.epoch to it } ?: (0L to 0L)
    if (now == toldPlace) return
    toldPlace = now
    Core.stand(view, now.first, now.second)
  }

  override fun onDraw(canvas: Canvas) {
    super.onDraw(canvas)
    // Before the screen, which may be newer than where its text is then, and never older.
    if (showing && view != 0L && frame.lines?.alternate == true) scrolled.read(view, frame.ground) else scrolled.clear()
    if (scrolled.steps != 0) wheeled(scrolled.steps)
    if (scrolled.moves) postInvalidateOnAnimation()
    pull()
    if (showing || frame.lines == null) readFrame()
    // React Native lets a view draw outside itself.
    canvas.clipRect(0, 0, width, height)
    // Nothing was read yet: what is behind it is the same.
    if (frame.ground != 0) canvas.drawColor(frame.ground)
    val lines = frame.lines ?: return
    tellPlace(lines)
    val top = edge - place.y.roundToLong()
    val left = (edge - place.x.roundToInt()).toFloat()
    val (from, to) = place.from() to place.to()
    canvas.save()
    canvas.translate(left, 0f)
    val region = scrolled.region?.takeIf { lines.alternate && scrolled.cols == lines.cols }
    val texts = region?.let { lines.screen + it.first..lines.screen + it.last }
    for (line in from until to) {
      if ((texts == null || line !in texts) && frame.has(line, line + 1)) {
        drawRow(canvas, frame, line, (top + line * cell.height).toFloat())
      }
    }
    if (texts != null) drawText(canvas, texts, top)
    if (texts == null || frame.cursorLine !in texts) drawCursor(canvas, top)
    canvas.restore()
    drawn?.trim()
    drawEdges(canvas)
    if (selects) drawMarks(canvas)
    reader.drawn()
  }

  /** The text of a full-screen program, in the rows of its screen that scroll, and what the program lays over it. */
  private fun drawText(canvas: Canvas, screen: LongRange, top: Long) {
    val high = cell.height
    val (first, last) = (top + screen.first * high).toFloat() to (top + screen.last * high).toFloat()
    val wide = cell.left(scrolled.cols).toFloat()
    canvas.save()
    canvas.clipRect(0f, first, wide, last + high)
    val start = first - (scrolled.part * high).roundToInt()
    for (row in 0 until scrolled.count) drawRow(canvas, scrolled, scrolled.top + row, start + row * high)
    for ((over, line, at) in listOf(
      Triple(scrolled.overFirst, screen.first, first),
      Triple(scrolled.overLast, screen.last, last)
    )) {
      if (over.first >= over.second || !frame.has(line, line + 1)) continue
      canvas.save()
      canvas.clipRect(cell.left(over.first).toFloat(), at, cell.left(over.second).toFloat(), at + high)
      canvas.drawColor(frame.ground)
      drawRow(canvas, frame, line, at)
      canvas.restore()
    }
    canvas.restore()
  }

  private fun drawRow(canvas: Canvas, rows: Rows, line: Long, at: Float) {
    if (!rows.isThere(line)) return
    canvas.save()
    canvas.translate(0f, at)
    if (drawn != null && canvas.isHardwareAccelerated) drawn.draw(canvas, rows, line, cell)
    else painter.draw(canvas, rows, rows.cells(line), rows.cols, cell)
    canvas.restore()
  }

  /** Hollow in a terminal that no key is typed in. What the keyboard composes stands at it. */
  private fun drawCursor(canvas: Canvas, top: Long) {
    val typedIn = keyboard.isOn()
    val composing = if (typedIn) keyboard.line.composing else ""
    if (composing.isNotEmpty()) {
      painter.composing(canvas, composing, frame, (top + frame.cursorLine * cell.height).toFloat(), cell)
      return
    }
    if (frame.cursorShape == 0) return
    val y = (top + frame.cursorLine * cell.height).toFloat()
    val (from, to) = cell.left(frame.cursorCol).toFloat() to cell.left(frame.cursorCol + 1).toFloat()
    val bottom = y + cell.height
    val thin = max(1f, density)
    cursor.color = frame.cursorColour
    if (frame.cursorShape == 1 && typedIn) {
      canvas.save()
      canvas.translate(0f, y)
      painter.under(canvas, frame, cell, cursor)
      canvas.restore()
      return
    }
    if (frame.cursorShape == 1) {
      canvas.drawRect(from, y, to, y + thin, cursor)
      canvas.drawRect(from, y + thin, from + thin, bottom - thin, cursor)
      canvas.drawRect(to - thin, y + thin, to, bottom - thin, cursor)
    }
    if (frame.cursorShape == 3) canvas.drawRect(from, y, from + thin, bottom, cursor)
    else canvas.drawRect(from, bottom - thin, to, bottom, cursor)
  }

  // ---- typing

  override fun onConfigurationChanged(to: Configuration) {
    super.onConfigurationChanged(to)
    if (showing && types) keyboard.ready()
  }

  override fun onCheckIsTextEditor() = types

  override fun onCreateInputConnection(info: EditorInfo): InputConnection? = if (types) keyboard.connect(info) else null

  override fun onKeyDown(code: Int, event: KeyEvent): Boolean =
    (types && keyboard.down(event)) || super.onKeyDown(code, event)

  override fun onKeyUp(code: Int, event: KeyEvent): Boolean =
    (types && keyboard.isOurs(event)) || super.onKeyUp(code, event)

  override fun onFocusChanged(gains: Boolean, direction: Int, from: Rect?) {
    super.onFocusChanged(gains, direction, from)
    if (!gains) keyboard.left()
    invalidate()
  }

  private fun typed(stroke: Stroke) {
    toEnd()
    onTyped(
      mapOf(
        "key" to (stroke.key ?: ""),
        "text" to (stroke.text ?: ""),
        "times" to stroke.times,
        "ctrl" to stroke.ctrl,
        "alt" to stroke.alt,
        "shift" to stroke.shift,
        "pasted" to stroke.pasted
      )
    )
  }

  /** A key of the app's own was pressed. Answers the text that was still composed. */
  fun typedElsewhere(): String {
    toEnd()
    val left = keyboard.line.composing
    keyboard.forget()
    return left
  }

  /** Whoever types looks at what comes of it. */
  private fun toEnd() {
    unselect()
    if (view != 0L) Core.leave(view)
    if (place.follows) return
    stop()
    place.toEnd()
    invalidate()
  }

  // ---- touch

  private val touch = ViewConfiguration.get(context)
  private val scroller = OverScroller(context)
  private val older = EdgeEffect(context)
  private val newer = EdgeEffect(context)
  private var velocity: VelocityTracker? = null

  private var axis = Axis.NONE
  private var isHeld = false
  private var pinching = false

  /** The touch stopped a fling, and is no tap. */
  private var stopped = false
  private var lastX = 0f
  private var lastY = 0f
  private var flungX = 0
  private var flungY = 0

  private val taps = GestureDetector(
    context,
    object : GestureDetector.SimpleOnGestureListener() {
      override fun onDoubleTap(e: MotionEvent): Boolean {
        if (!stopped) turn(e.x, e.y)
        return true
      }

      override fun onLongPress(e: MotionEvent) {
        if (axis == Axis.NONE && !pinching) select(e.x, e.y)
      }

      // A second tap would show the whole width, where there is more of it than fits. Nothing waits for one elsewhere.
      override fun onSingleTapUp(e: MotionEvent): Boolean {
        if (!canTurn()) tapped(e.x, e.y)
        return true
      }

      override fun onSingleTapConfirmed(e: MotionEvent): Boolean {
        if (canTurn()) tapped(e.x, e.y)
        return true
      }
    }
  )

  private val pinches = ScaleGestureDetector(
    context,
    object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
      private var size = 0f
      private var before = 0f

      override fun onScaleBegin(detector: ScaleGestureDetector): Boolean {
        pinching = true
        axis = Axis.NONE
        size = cell.text / density
        before = read
        return true
      }

      override fun onScale(detector: ScaleGestureDetector): Boolean {
        size = (size * detector.scaleFactor).coerceIn(1f, MOST)
        pinchTo(size, detector.focusX, detector.focusY)
        return true
      }

      override fun onScaleEnd(detector: ScaleGestureDetector) {
        pinching = false
        // On the way to the whole width it was as small as that, which is nothing to go back to.
        if (isWhole) read = before
        if (read == before) return
        onTextSize(mapOf("size" to read))
        tellRoom()
      }
    }
  ).apply { isQuickScaleEnabled = false }

  private fun pinchTo(size: Float, atX: Float, atY: Float) {
    val whole = wholeSize()
    isWhole = !fits && whole < READ && size <= whole
    if (!isWhole) {
      val least = if (!fits && whole < READ) whole else LEAST
      read = ((size / STEP).roundToInt() * STEP).coerceIn(max(LEAST, least), MOST)
    }
    resize(atX, atY)
  }

  private fun canTurn() = !fits && (isWhole || leastSize() != LEAST)

  private fun tapped(x: Float, y: Float) {
    if (stopped || !showing) return
    if (selects) {
      unselect()
      return
    }
    val link = if (view != 0L && frame.lines != null) Core.link(view, rowAt(y), colAt(x)) else ""
    if (link != "") onLink(mapOf("url" to link))
    else if (types) keyboard.open()
  }

  // ---- selecting

  /** Whether something is selected. */
  private var selects = false

  /** A finger moves an end of it: how far that is from the finger, once it has moved at all. */
  private var pulls = false
  private var pulled = false
  private var pullFrom = 0f to 0f
  private var pullAt = 0f to 0f
  private var offset = 0f to 0f

  /** When it was last pulled past an edge, or 0. */
  private var pulledPast = 0L

  /** The row at `y`: a line's number, or on a full-screen program's screen the row of that. */
  private fun rowAt(y: Float): Double {
    val row = (y - edge + place.y) / cell.height
    val lines = frame.lines ?: return row
    return if (lines.alternate) row - lines.screen else row
  }

  private fun colAt(x: Float): Int {
    val last = (frame.lines?.cols ?: 1) - 1
    return floor((x - edge + place.x) / cell.width).toInt().coerceIn(0, last)
  }

  /** Selects the word there, which the finger goes on from. */
  private fun select(x: Float, y: Float) {
    if (view == 0L || !showing || !Core.select(view, rowAt(y), colAt(x))) return
    marks.hideBar()
    if (!selects) {
      place.stay()
      onSelects(mapOf("on" to true))
    }
    selects = true
    performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
    startPull(x, y, 0f to 0f)
  }

  private fun startPull(x: Float, y: Float, offset: Pair<Float, Float>) {
    pulls = true
    pulled = false
    pullFrom = x to y
    pullAt = pullFrom
    this.offset = offset
    pulledPast = 0L
    isStale = true
    invalidate()
  }

  /** The finger that has an end of it is there now. */
  private fun pullTo(x: Float, y: Float) {
    pullAt = x to y
    val slop = touch.scaledTouchSlop
    if (!pulled && abs(x - pullFrom.first) <= slop && abs(y - pullFrom.second) <= slop) return
    pulled = true
    dragEnd()
    invalidate()
  }

  private fun dragEnd() {
    val (top, foot) = edge.toFloat() to (height - covered - edge).toFloat()
    val y = (pullAt.second + offset.second).coerceIn(top, max(top, foot - 1))
    Core.drag(view, rowAt(y), colAt(pullAt.first + offset.first))
  }

  /** Scrolls under a finger that has an end of it at the top or at the foot, the faster the further it is there. */
  private fun pull() {
    if (!pulls || !pulled) return
    val y = pullAt.second + offset.second
    val near = cell.height * NEAR
    val foot = height - covered - edge
    val past = when {
      y < edge + near -> max(-MOST_PAST, (y - edge - near) / near)
      y > foot - near -> min(MOST_PAST, (y - foot + near) / near)
      else -> 0f
    }
    if (past == 0f) {
      if (pulledPast != 0L) holdStill()
      pulledPast = 0L
      return
    }
    val now = System.nanoTime()
    if (pulledPast != 0L) {
      val passed = min(now - pulledPast, 50_000_000L) / 1e9
      scroll(past * abs(past) * PULLS * cell.height * passed, 0.0)
      dragEnd()
    }
    pulledPast = now
    postInvalidateOnAnimation()
  }

  /** The program is not kept ahead of a text that stands. */
  private fun holdStill() {
    if (view != 0L) Core.hold(view, wheelAt.first, wheelAt.second)
  }

  private fun endPull() {
    pulls = false
    pulledPast = 0L
    holdStill()
    settle()
    marks.showBar()
  }

  private fun chosen(item: Int) {
    if (view == 0L) return
    when (item) {
      android.R.id.copy -> if (copy()) unselect()
      android.R.id.selectAll -> {
        Core.selectAll(view)
        isStale = true
        invalidate()
      }
      android.R.id.paste -> {
        unselect()
        onPaste(Unit)
      }
    }
  }

  /** Copies what is selected. Blanks alone leave what was copied before. */
  private fun copy(): Boolean {
    val text = Core.selected(view)
    if (text == "") return true
    val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
    return try {
      clipboard.setPrimaryClip(ClipData.newPlainText("Terminal", text))
      true
    } catch (_: RuntimeException) {
      // Android hands it over in one piece, which has a most.
      Toast.makeText(context, "Too much to copy", Toast.LENGTH_SHORT).show()
      false
    }
  }

  fun unselect() {
    if (!selects) return
    selects = false
    pulls = false
    marks.hideBar()
    if (view != 0L) Core.unselect(view)
    place.goOn()
    onSelects(mapOf("on" to false))
    isStale = true
    invalidate()
  }

  private fun drawMarks(canvas: Canvas) {
    val lines = frame.lines ?: return
    val region = scrolled.region
    val selected = if (region != null) scrolled.selected else frame.selected
    if (selected == null) {
      // The core let go of it, as its lines are no more.
      post { unselect() }
      return
    }
    val high = cell.height
    val top = edge - place.y.roundToLong()
    // Where line 0 of what it is in is, and the room that has.
    val zero: Double
    val room: ClosedFloatingPointRange<Float>
    if (region == null) {
      zero = top.toDouble()
      room = edge.toFloat()..(height - covered).toFloat()
    } else {
      val first = (top + (lines.screen + region.first) * high).toFloat()
      val last = (top + (lines.screen + region.last + 1) * high).toFloat()
      zero = first - (scrolled.part + scrolled.top) * high
      room = max(first, edge.toFloat())..max(first, min(last, (height - covered).toFloat()))
    }
    val left = edge - place.x.roundToInt()
    fun end(line: Long, col: Int): End? {
      val at = (zero + line * high).toFloat()
      return End((left + cell.left(col)).toFloat(), at, at + high).takeIf { it.foot > room.start + 1 && it.top < room.endInclusive - 1 }
    }
    val ends = end(selected.from, selected.fromCol) to end(selected.to, selected.toCol + 1)
    marks.draw(canvas, ends, frame.cursorColour, room.start, (height - covered).toFloat())
  }

  // ---- for whoever has it read to them

  private fun said(): List<Said> {
    val lines = frame.lines ?: return emptyList()
    val region = scrolled.region?.takeIf { lines.alternate }
    val top = edge - place.y.roundToLong()
    val foot = height - covered
    return (place.from() until place.to()).mapNotNull { line ->
      val at = (top + line * cell.height).toInt()
      if (at + cell.height <= 0 || at >= foot) return@mapNotNull null
      val row = (line - lines.screen).toInt()
      val text = when {
        region != null && row in region -> scrolled.said(scrolled.top + row - region.first)
        frame.has(line, line + 1) -> frame.said(line)
        else -> ""
      }
      if (text == "") null else Said(text, Rect(0, max(0, at), width, min(foot, at + cell.height)))
    }
  }

  override fun dispatchHoverEvent(event: MotionEvent) = reader.dispatchHoverEvent(event) || super.dispatchHoverEvent(event)

  /** Whether the app turns with the phone. One that is left says nothing where the next is shown by then. */
  private fun turns(on: Boolean) {
    if (on) turning = WeakReference(this)
    else if (turning?.get() === this) turning = null
    else return
    appContext.currentActivity?.requestedOrientation =
      if (on) ActivityInfo.SCREEN_ORIENTATION_USER else ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
  }

  /** From the size to read at to the whole width, or back. */
  private fun turn(atX: Float, atY: Float) {
    if (!canTurn()) return
    isWhole = !isWhole
    resize(atX, atY)
  }

  /**
   * Whether the finger is this view's and no page's. `OwnSwipe` in the app asks
   * before the page sees where the finger went, and from the first yes on gives
   * it to [onTouchEvent] itself. Until then the page may take it, and
   * [onTouchEvent] is told that it was cancelled.
   */
  override fun onInterceptTouchEvent(event: MotionEvent): Boolean =
    isHeld && event.actionMasked != MotionEvent.ACTION_DOWN &&
      (pulls || event.pointerCount > 1 || axisAt(event) != Axis.NONE)

  @SuppressLint("ClickableViewAccessibility")
  override fun onTouchEvent(event: MotionEvent): Boolean {
    // `OwnSwipe` tells the end of a touch as well as Android.
    if (!isHeld && event.actionMasked != MotionEvent.ACTION_DOWN) return true
    if (event.actionMasked == MotionEvent.ACTION_DOWN) {
      stopped = !scroller.isFinished
      stop()
      isHeld = true
      wheelAt = cellAt(event.x, event.y)
      if (view != 0L) Core.hold(view, wheelAt.first, wheelAt.second)
      axis = Axis.NONE
      velocity = VelocityTracker.obtain()
      follow(event)
      val first = if (selects) marks.at(event.x, event.y) else null
      if (first != null) {
        Core.grab(view, first)
        startPull(event.x, event.y, marks.offset(first, event.x, event.y))
      }
      if (selects) marks.hideBar()
    }
    if (pulls) {
      // It is the one finger's until that is up.
      when (event.actionMasked) {
        MotionEvent.ACTION_MOVE -> pullTo(event.x, event.y)
        MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
          val called = MotionEvent.obtain(event)
          called.action = MotionEvent.ACTION_CANCEL
          taps.onTouchEvent(called)
          called.recycle()
          isHeld = false
          velocity?.recycle()
          velocity = null
          endPull()
        }
      }
      return true
    }
    taps.onTouchEvent(event)
    pinches.onTouchEvent(event)
    velocity?.addMovement(event)
    when (event.actionMasked) {
      MotionEvent.ACTION_MOVE -> if (!pinching) drag(event)
      // What is left of the fingers starts a drag of its own.
      MotionEvent.ACTION_POINTER_DOWN, MotionEvent.ACTION_POINTER_UP -> {
        axis = Axis.NONE
        velocity?.clear()
        follow(event)
      }
      MotionEvent.ACTION_UP -> letGo(true)
      MotionEvent.ACTION_CANCEL -> letGo(false)
    }
    return true
  }

  /** Measures a drag from where the first finger that stays is now. */
  private fun follow(event: MotionEvent) {
    val leaving = if (event.actionMasked == MotionEvent.ACTION_POINTER_UP) event.actionIndex else -1
    val finger = if (leaving == 0) 1 else 0
    lastX = event.getX(finger)
    lastY = event.getY(finger)
  }

  /** What the finger moves, or begins to with this. */
  private fun axisAt(event: MotionEvent): Axis {
    if (axis != Axis.NONE) return axis
    val (dx, dy) = lastX - event.x to lastY - event.y
    return axisOf(dx, dy, touch.scaledTouchSlop.toFloat(), GIVEN * density, place.goesSideways(dx.toDouble()))
  }

  private fun drag(event: MotionEvent) {
    val (dx, dy) = lastX - event.x to lastY - event.y
    if (axis == Axis.NONE) {
      axis = axisAt(event)
      if (axis == Axis.NONE) return
      // The text starts from under the finger, and not with a jump.
      follow(event)
      return
    }
    follow(event)
    if (axis == Axis.ACROSS) {
      place.move(dx.toDouble(), 0.0)
    } else {
      val over = scroll(dy.toDouble(), 0.0).toFloat()
      if (over < 0 && stretches) older.onPull(-over / height, event.x / width)
      if (over > 0 && stretches) newer.onPull(over / height, 1 - event.x / width)
    }
    invalidate()
  }

  /** The cell a drag began at, from 1, which the program is told the wheel turns over. */
  private var wheelAt = 1 to 1

  private fun cellAt(x: Float, y: Float): Pair<Int, Int> {
    val lines = frame.lines ?: return 1 to 1
    val col = floor((x - edge + place.x) / cell.width).toInt()
    val row = floor((y - edge + place.y) / cell.height).toLong() - lines.screen
    return col.coerceIn(0, lines.cols - 1) + 1 to row.coerceIn(0, lines.rows - 1L).toInt() + 1
  }

  /**
   * Moves it down by `dy`, and a full-screen program's text by what there is no
   * room for. A fling has `rest` to go after that. Answers what is left.
   */
  private fun scroll(dy: Double, rest: Double): Double {
    val over = place.move(0.0, dy)
    if (over == 0.0 || !frame.wheels || view == 0L) return over
    return -Core.go(view, -over / cell.height, -rest / cell.height) * cell.height
  }

  private fun wheeled(steps: Int) {
    onWheel(mapOf("steps" to steps, "col" to wheelAt.first, "row" to wheelAt.second))
  }

  /** Nothing moves it any more. */
  private fun settle() {
    place.settle()
    if (view != 0L) Core.release(view)
    invalidate()
  }

  private fun letGo(flings: Boolean) {
    isHeld = false
    if (selects) marks.showBar()
    older.onRelease()
    newer.onRelease()
    val tracker = velocity
    velocity = null
    if (flings && axis != Axis.NONE && tracker != null) {
      tracker.computeCurrentVelocity(1000, touch.scaledMaximumFlingVelocity.toFloat())
      val across = axis == Axis.ACROSS
      val speed = -(if (across) tracker.xVelocity else tracker.yVelocity).roundToInt()
      if (abs(speed) >= touch.scaledMinimumFlingVelocity) {
        flungX = 0
        flungY = 0
        // Lines may come while it goes on, so its end is looked at in each frame.
        scroller.fling(0, 0, if (across) speed else 0, if (across) 0 else speed, -FAR, FAR, -FAR, FAR)
      }
    }
    tracker?.recycle()
    if (scroller.isFinished) settle()
    invalidate()
  }

  override fun computeScroll() {
    if (scroller.isFinished) return
    scroller.computeScrollOffset()
    val (dx, dy) = scroller.currX - flungX to scroller.currY - flungY
    flungX = scroller.currX
    flungY = scroller.currY
    val x = place.x
    place.move(dx.toDouble(), 0.0)
    val over = scroll(dy.toDouble(), (scroller.finalY - scroller.currY).toDouble())
    val atSide = dx != 0 && place.x == x
    if (over != 0.0 || atSide) {
      if (over < 0 && stretches) older.onAbsorb(scroller.currVelocity.toInt())
      if (over > 0 && stretches) newer.onAbsorb(scroller.currVelocity.toInt())
      stop()
    }
    // It is finished with its last step, and no other call says so.
    if (scroller.isFinished) settle() else postInvalidateOnAnimation()
  }

  private fun stop() {
    if (scroller.isFinished) return
    scroller.forceFinished(true)
    settle()
  }

  /** Whether the text gives at its ends. A full-screen program's stands still there, as it says itself where it ends. */
  private val stretches get() = !frame.wheels

  private fun drawEdges(canvas: Canvas) {
    if (!older.isFinished) {
      older.setSize(width, height)
      if (older.draw(canvas)) postInvalidateOnAnimation()
    }
    if (!newer.isFinished) {
      canvas.save()
      canvas.rotate(180f, width / 2f, height / 2f)
      newer.setSize(width, height)
      if (newer.draw(canvas)) postInvalidateOnAnimation()
      canvas.restore()
    }
  }

  private companion object {
    /** Further than any fling. */
    const val FAR = 1 shl 28

    /** The one the app turns with. */
    var turning: WeakReference<TerminalView>? = null

    /** How near the top or the foot a finger with a selection's end scrolls, in rows, and how far past that it goes faster. */
    const val NEAR = 1.5f
    const val MOST_PAST = 3f

    /** The rows a second it scrolls right at the edge. */
    const val PULLS = 12.0

    /** The size to read at until the user chose one, in dp. */
    const val READ = 12.5f

    /** Where each terminal was left, for the next view of it. */
    val kept = LinkedHashMap<String, Kept>()

    fun nameOf(which: Terminal) = "${which.kind}/${which.id}/${which.host}"
  }
}

/**
 * Rows as they were drawn, by what they look like. The phone plays one again
 * without JavaScript, the core or the text, wherever it is by then.
 */
@RequiresApi(Build.VERSION_CODES.Q)
private class Drawn(private val painter: RowPainter) {
  /** The one drawn last is last. */
  private val nodes = LinkedHashMap<Long, RenderNode>(MOST * 2, 0.75f, true)
  private val spare = ArrayDeque<RenderNode>()

  fun draw(canvas: Canvas, rows: Rows, line: Long, cell: Cell) {
    val node = nodes.getOrPut(rows.hash(line)) { spare.removeLastOrNull() ?: RenderNode("row") }
    if (!node.hasDisplayList()) {
      node.setPosition(0, 0, cell.left(rows.cols), cell.height)
      // A slanted letter and a mark reach out of their cell.
      node.clipToBounds = false
      val into = node.beginRecording()
      try {
        painter.draw(into, rows, rows.cells(line), rows.cols, cell)
      } finally {
        node.endRecording()
      }
    }
    canvas.drawRenderNode(node)
  }

  /** The rows are another size. */
  fun forget() = trim(0)

  /** Lets go of those that were not drawn for longest, whose memory the next ones take. */
  fun trim(most: Int = MOST) {
    val each = nodes.values.iterator()
    while (nodes.size > most && each.hasNext()) {
      val node = each.next()
      each.remove()
      node.discardDisplayList()
      spare.addLast(node)
    }
  }

  private companion object {
    /** A few screens of them. */
    const val MOST = 300
  }
}
