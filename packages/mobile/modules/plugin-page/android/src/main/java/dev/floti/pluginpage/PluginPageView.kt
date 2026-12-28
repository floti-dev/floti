package dev.floti.pluginpage

import android.annotation.SuppressLint
import android.content.Context
import android.net.Uri
import android.view.GestureDetector
import android.view.MotionEvent
import android.view.ViewConfiguration
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.webkit.JavaScriptReplyProxy
import androidx.webkit.WebMessageCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import dev.floti.terminal.GIVEN
import expo.modules.kotlin.AppContext
import expo.modules.kotlin.records.Field
import expo.modules.kotlin.records.Record
import expo.modules.kotlin.viewevent.EventDispatcher
import expo.modules.kotlin.views.ExpoView
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ExecutionException
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException
import java.util.concurrent.atomic.AtomicInteger

/** What the wrapper page calls the app by. It is in no other page. */
private const val APP = "flotiApp"

/** What `sideways` calls the view by, and takes from the page it runs in before that runs. */
private const val WAYS = "flotiWays"

/** How long the app has to answer what a page asked for: a large file over a slow link. */
private const val ANSWER_SECONDS = 120L

/** The most the wrapper may have said that the app has not taken. */
private const val WAITING_BYTES = 64L * 1024 * 1024

/**
 * What the wrapper may frame: what `shouldInterceptRequest` is asked for, which
 * answers for the page's origin alone. A frame that follows a link its policy
 * refuses shows the browser's error in place of the page, and so does one
 * that goes from https to http.
 */
private const val FRAME_POLICY = "frame-src https: http:; upgrade-insecure-requests"

class Page : Record {
  @Field val wrapper: String = ""

  @Field val origin: String = ""

  @Field val sideways: String = ""

  @Field val headers: Map<String, String> = emptyMap()
}

/**
 * One page, of a plugin or an artifact. Every request it makes is answered here,
 * never by the network: the wrapper from the app, the page's origin by the app,
 * and anything else with nothing, which leaves the page as it is.
 */
class PluginPageView(context: Context, appContext: AppContext) : ExpoView(context, appContext) {
  private val onAsked by EventDispatcher()
  private val onSaid by EventDispatcher()
  private val onStopped by EventDispatcher()

  private var web: WebView? = null
  private var headers: Map<String, String> = emptyMap()
  private var reply: JavaScriptReplyProxy? = null
  private val asked = ConcurrentHashMap<Int, CompletableFuture<WebResourceResponse>>()
  private val lastAsked = AtomicInteger()
  private val said = HashMap<Int, ByteArray>()
  private var waiting = 0L
  private var lastSaid = 0
  private var tapped = 0L
  private val finger = Finger(ViewConfiguration.get(context).scaledTouchSlop.toFloat(), GIVEN * resources.displayMetrics.density)

  @Volatile private var ended = false

  fun open(page: Page) {
    if (web != null || ended || !supported) return
    headers = page.headers
    val made = webView(page)
    web = made
    addView(made, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
    whenSealed(context) { if (web === made) made.loadUrl("$WRAPPER/") }
  }

  fun answer(id: Int, status: Int, contentType: String, body: ByteArray) {
    asked.remove(id)?.complete(response(status, contentType, body, headers))
  }

  fun take(id: Int): ByteArray? = said.remove(id)?.also { waiting -= it.size }

  fun send(message: ByteArray) {
    reply?.postMessage(message)
  }

  fun end() {
    ended = true
    reply = null
    said.clear()
    waiting = 0
    // The browser's threads wait on these.
    for (id in asked.keys) asked.remove(id)?.complete(missing())
    web?.let {
      removeView(it)
      it.destroy()
    }
    web = null
  }

  private fun stop() {
    if (ended) return
    end()
    onStopped(emptyMap<String, Any>())
  }

  /**
   * Whether the finger is this page's and not the pages' beside it. `OwnSwipe`
   * in the app asks before those see where the finger went, and from the first
   * yes on gives it to [onTouchEvent] itself.
   */
  override fun onInterceptTouchEvent(event: MotionEvent): Boolean =
    event.actionMasked != MotionEvent.ACTION_DOWN && finger.moved(event.x, event.y, event.pointerCount)

  /** Android's own way to the web view, until the page has the finger. */
  override fun dispatchTouchEvent(event: MotionEvent): Boolean {
    if (event.actionMasked == MotionEvent.ACTION_DOWN) finger.down(event.x, event.y)
    return super.dispatchTouchEvent(event)
  }

  /** `OwnSwipe` tells the end of a touch the page never had as well. */
  @SuppressLint("ClickableViewAccessibility")
  override fun onTouchEvent(event: MotionEvent): Boolean {
    val isPages = finger.isPages
    if (event.actionMasked == MotionEvent.ACTION_UP || event.actionMasked == MotionEvent.ACTION_CANCEL) finger.lost()
    if (isPages) web?.dispatchTouchEvent(event)
    return true
  }

  /** That the page has the finger is told to what is under it as a cancel, which would end what the page does with it. */
  private inner class Web(context: Context) : WebView(context) {
    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent) =
      (finger.isPages && event.actionMasked == MotionEvent.ACTION_CANCEL) || super.onTouchEvent(event)
  }

  @SuppressLint("ClickableViewAccessibility", "RequiresFeature")
  private fun webView(page: Page): WebView =
    sealedWebView(context, ::Web).apply {
      webViewClient = Client(page)
      val detector = GestureDetector(
        context,
        object : GestureDetector.SimpleOnGestureListener() {
          override fun onSingleTapUp(event: MotionEvent): Boolean {
            tapped = System.currentTimeMillis()
            return false
          }

          // It selects text from here on, or drags what it holds.
          override fun onLongPress(event: MotionEvent) = finger.held()
        }
      )
      setOnTouchListener { _, event ->
        detector.onTouchEvent(event)
        false
      }
      WebViewCompat.addWebMessageListener(this, APP, setOf(WRAPPER)) { _, message, origin, isMainFrame, proxy ->
        if (isMainFrame && origin == Uri.parse(WRAPPER) && message.type == WebMessageCompat.TYPE_ARRAY_BUFFER) {
          hear(message.arrayBuffer, proxy)
        }
      }
      // An older WebView has no way to tell: a drag sideways is then the pages' beside this one.
      if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
        WebViewCompat.addWebMessageListener(this, WAYS, setOf("*")) { _, message, _, _, _ ->
          if (message.type == WebMessageCompat.TYPE_STRING) finger.moves(message.data.orEmpty())
        }
        WebViewCompat.addDocumentStartJavaScript(this, page.sideways, setOf("*"))
      }
    }

  private fun hear(message: ByteArray, proxy: JavaScriptReplyProxy) {
    if (ended) return
    reply = proxy
    waiting += message.size
    if (waiting > WAITING_BYTES) return stop()
    val id = ++lastSaid
    said[id] = message
    onSaid(mapOf("id" to id, "tapped" to tapped.toDouble()))
  }

  private inner class Client(private val page: Page) : WebViewClient() {
    /** Called on the browser's own threads, which may wait. It never answers null, which would ask the network. */
    override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse {
      val origin = originOf(request)
      if (request.method != "GET") return missing()
      if (request.isForMainFrame) {
        if (origin != WRAPPER || request.url.encodedPath != "/") return missing()
        return html(page.wrapper, FRAME_POLICY)
      }
      return if (origin == page.origin) ask(request.url.encodedPath ?: "/") else nowhere()
    }

    /** The wrapper stays where it is, and the page's frame on its own origin. */
    override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean =
      request.isForMainFrame || originOf(request) != page.origin

    override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
      stop()
      return true
    }
  }

  private fun ask(path: String): WebResourceResponse {
    val id = lastAsked.incrementAndGet()
    val answer = CompletableFuture<WebResourceResponse>()
    asked[id] = answer
    // `end` sets this before it answers what is waiting.
    if (ended) return missing()
    post { if (!ended) onAsked(mapOf("id" to id, "path" to path)) }
    return try {
      answer.get(ANSWER_SECONDS, TimeUnit.SECONDS)
    } catch (_: TimeoutException) {
      missing()
    } catch (_: ExecutionException) {
      missing()
    } finally {
      asked.remove(id)
    }
  }
}
