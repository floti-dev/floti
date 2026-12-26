package dev.floti.terminal

import android.annotation.SuppressLint
import android.content.Context
import android.content.res.Configuration
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RenderNode
import android.os.Build
import android.os.SystemClock
import android.view.GestureDetector
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.VelocityTracker
import android.view.ViewConfiguration
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.widget.EdgeEffect
import android.widget.OverScroller
import androidx.annotation.RequiresApi
import expo.modules.kotlin.AppContext
import expo.modules.kotlin.records.Field
import expo.modules.kotlin.records.Record
import expo.modules.kotlin.viewevent.EventDispatcher
import expo.modules.kotlin.views.ExpoView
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

/** Rows read before and after those in view, so that a fling reads now and then and not for every line. */
private const val AROUND = 12L

/** How many terminals' places are remembered while the app runs. */
private const val PLACES = 32

/**
 * One of the core's terminals. It reads the rows in view, keeps each as drawn,
 * and draws one again only when it looks different, so that a scroll moves what
 * is there. A full-screen program is scrolled by its own wheel. What is typed
 * goes to the app, which knows the session. Selecting text is to come.
 */
@SuppressLint("ViewConstructor")
class TerminalView(context: Context, appContext: AppContext) : ExpoView(context, appContext) {
  private val onRoom by EventDispatcher()
  private val onTextSize by EventDispatcher()
  private val onTyped by EventDispatcher()
  private val onPaste by EventDispatcher<Unit>()
  private val onWheel by EventDispatcher()

  private val density = resources.displayMetrics.density
  private val edge = (EDGE * density).roundToInt()
  private val painter = RowPainter(Fonts.of(context))
  private val frame = Frame()
  private val place = Place()
  private val rows: Rows? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) Rows(painter) else null
  private val cursor = Paint()

  internal val keyboard = Keyboard(this, ::typed) { onPaste(Unit) }

  private var terminal: Terminal? = null
  private var wheel = Wheel(Pace(), ::wheeled)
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
      if (value) {
        invalidate()
        if (types) keyboard.ready()
      } else {
        stop()
        keyboard.close()
      }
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
    isFocusable = true
    isFocusableInTouchMode = true
    // Its own cursor says that it is typed in.
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) defaultFocusHighlightEnabled = false
    contentDescription = "Terminal"
    place.cells(cell.width.toDouble(), cell.height.toDouble(), 0.0, 0.0)
  }

  fun open(which: Terminal) {
    if (view != 0L) return
    terminal = which
    wheel = Wheel(paces.getOrPut(nameOf(which)) { Pace() }, ::wheeled)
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
    rows?.forget()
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
      followProgram(lines)
      val cols = lines.cols
      place.show(lines, isHeld)
      if (lines.alternate != wasAlternate) {
        wasAlternate = lines.alternate
        tellRoom()
      }
      if (cols != laidFor) {
        laidFor = cols
        rows?.forget()
        resize()
      }
    }
  }

  /** A full-screen program's rows as they last were, and the row its cursor was in. */
  private var programWas: LongArray? = null
  private var programEpoch = 0L
  private var cursorWas = 0L

  /** Sees what a full-screen program did with the wheel. */
  private fun followProgram(lines: Lines) {
    val now = frame.screen()
    val before = programWas
    programWas = now
    if (now == null || before == null || programEpoch != lines.epoch || !frame.wheels) {
      programEpoch = lines.epoch
      wheel.begin(lines.rows)
    } else if (!now.contentEquals(before) || frame.cursorLine != cursorWas) {
      val moved = wheel.drew(before, now, frame.asArrows && frame.cursorLine != cursorWas, SystemClock.uptimeMillis())
      if (moved != null) rows?.move(lines.screen + moved.from, lines.screen + moved.to, moved.rows.toLong())
    }
    cursorWas = frame.cursorLine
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
    if (showing || frame.lines == null) readFrame()
    // React Native lets a view draw outside itself.
    canvas.clipRect(0, 0, width, height)
    canvas.drawColor(if (frame.ground == 0) GROUND else frame.ground)
    val lines = frame.lines ?: return
    tellPlace(lines)
    if (wheel.tick(SystemClock.uptimeMillis())) postInvalidateOnAnimation()
    val top = edge - place.y.roundToLong()
    val left = (edge - place.x.roundToInt()).toFloat()
    val (from, to) = place.from() to place.to()
    canvas.save()
    canvas.translate(left, 0f)
    val ahead = if (wheel.region == null) 0 else (wheel.offset * cell.height).roundToInt()
    val scrolled = wheel.region?.takeIf { ahead != 0 }?.let { lines.screen + it.first..lines.screen + it.last }
    for (line in from until to) if (scrolled == null || line !in scrolled) drawRow(canvas, line, top, lines.cols)
    if (scrolled != null) {
      canvas.save()
      canvas.clipRect(
        0f,
        (top + scrolled.first * cell.height).toFloat(),
        cell.left(lines.cols).toFloat(),
        (top + (scrolled.last + 1) * cell.height).toFloat()
      )
      for (line in scrolled) drawRow(canvas, line, top + ahead, lines.cols)
      if (frame.cursorLine in scrolled) drawCursor(canvas, top + ahead)
      canvas.restore()
    }
    if (scrolled == null || frame.cursorLine !in scrolled) drawCursor(canvas, top)
    canvas.restore()
    rows?.trim(from - AROUND, to + AROUND)
    drawEdges(canvas)
  }

  private fun drawRow(canvas: Canvas, line: Long, top: Long, cols: Int) {
    if (!frame.has(line, line + 1) || !frame.isThere(line)) return
    canvas.save()
    canvas.translate(0f, (top + line * cell.height).toFloat())
    if (rows != null && canvas.isHardwareAccelerated) rows.draw(canvas, frame, line, cols, cell)
    else painter.draw(canvas, frame, frame.cells(line), cols, cell)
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

  private enum class Axis { NONE, ACROSS, DOWN }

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

      // A second tap would show the whole width, where there is more of it than fits. Nothing waits for one elsewhere.
      override fun onSingleTapUp(e: MotionEvent): Boolean {
        if (!canTurn()) tapped()
        return true
      }

      override fun onSingleTapConfirmed(e: MotionEvent): Boolean {
        if (canTurn()) tapped()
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

  private fun tapped() {
    if (!stopped && types && showing) keyboard.open()
  }

  /** From the size to read at to the whole width, or back. */
  private fun turn(atX: Float, atY: Float) {
    if (!canTurn()) return
    isWhole = !isWhole
    resize(atX, atY)
  }

  @SuppressLint("ClickableViewAccessibility")
  override fun onTouchEvent(event: MotionEvent): Boolean {
    if (event.actionMasked == MotionEvent.ACTION_DOWN) {
      parent?.requestDisallowInterceptTouchEvent(true)
      stopped = !scroller.isFinished
      stop()
      isHeld = true
      wheel.hold()
      wheelAt = cellAt(event.x, event.y)
      axis = Axis.NONE
      velocity = VelocityTracker.obtain()
      follow(event)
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

  private fun drag(event: MotionEvent) {
    val (dx, dy) = lastX - event.x to lastY - event.y
    if (axis == Axis.NONE) {
      val slop = touch.scaledTouchSlop
      if (abs(dx) <= slop && abs(dy) <= slop) return
      axis = if (abs(dx) > abs(dy) && place.scrollsSideways) Axis.ACROSS else Axis.DOWN
      // The text starts from under the finger, and not with a jump.
      follow(event)
      return
    }
    follow(event)
    if (axis == Axis.ACROSS) {
      place.move(dx.toDouble(), 0.0)
    } else {
      val over = scroll(dy.toDouble()).toFloat()
      if (over < 0) older.onPull(-over / height, event.x / width)
      if (over > 0) newer.onPull(over / height, 1 - event.x / width)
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

  /** Moves it down by `dy`, and a full-screen program by what there is no room for. Answers what is left. */
  private fun scroll(dy: Double): Double {
    val over = place.move(0.0, dy)
    if (over == 0.0 || !frame.wheels) return over
    return -wheel.move(-over / cell.height, SystemClock.uptimeMillis()) * cell.height
  }

  private fun wheeled(steps: Int) {
    onWheel(mapOf("steps" to steps, "col" to wheelAt.first, "row" to wheelAt.second))
  }

  /** Nothing moves it any more. */
  private fun settle() {
    place.settle()
    wheel.release()
    invalidate()
  }

  private fun letGo(flings: Boolean) {
    isHeld = false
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
    val over = scroll(dy.toDouble())
    val atSide = dx != 0 && place.x == x
    if (over != 0.0 || atSide) {
      if (over < 0) older.onAbsorb(scroller.currVelocity.toInt())
      if (over > 0) newer.onAbsorb(scroller.currVelocity.toInt())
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

    /** The size to read at until the user chose one, in dp. */
    const val READ = 12.5f

    /** The terminal's ground is its own in every theme (DESIGN.md, "Foreign-ground islands"). */
    const val GROUND = 0xff11121a.toInt()

    /** Where each terminal was left, for the next view of it. */
    val kept = LinkedHashMap<String, Kept>()

    /** What each terminal's program does with the wheel. */
    val paces = HashMap<String, Pace>()

    fun nameOf(which: Terminal) = "${which.kind}/${which.id}/${which.host}"
  }
}

/** The rows as they were drawn, by their lines. The phone plays one again without JavaScript, the core or the text. */
@RequiresApi(Build.VERSION_CODES.Q)
private class Rows(private val painter: RowPainter) {
  private class Drawn(val node: RenderNode, var hash: Long)

  private val drawn = HashMap<Long, Drawn>()
  private val spare = ArrayDeque<Drawn>()

  fun draw(canvas: Canvas, frame: Frame, line: Long, cols: Int, cell: Cell) {
    val row = drawn.getOrPut(line) { spare.removeLastOrNull() ?: Drawn(RenderNode("row"), 0) }
    val hash = frame.hash(line)
    if (row.hash != hash || !row.node.hasDisplayList()) {
      row.hash = hash
      row.node.setPosition(0, 0, cell.left(cols), cell.height)
      // A slanted letter and a mark reach out of their cell.
      row.node.clipToBounds = false
      val into = row.node.beginRecording()
      try {
        painter.draw(into, frame, frame.cells(line), cols, cell)
      } finally {
        row.node.endRecording()
      }
    }
    canvas.drawRenderNode(row.node)
  }

  /** The rows between `from` and `to` went down by `by`, and look as they did. */
  fun move(from: Long, to: Long, by: Long) {
    val went = (from until to).mapNotNull { line -> drawn.remove(line)?.let { line + by to it } }
    for ((line, row) in went) {
      if (line in from until to) {
        drawn[line] = row
      } else {
        row.node.discardDisplayList()
        spare.addLast(row)
      }
    }
  }

  /** The rows are another size. */
  fun forget() = trim(0, 0)

  /** Lets go of the rows outside `from` until `to`, whose memory the next ones take. */
  fun trim(from: Long, to: Long) {
    val each = drawn.entries.iterator()
    while (each.hasNext()) {
      val (line, row) = each.next()
      if (line in from until to) continue
      each.remove()
      row.node.discardDisplayList()
      spare.addLast(row)
    }
  }
}
