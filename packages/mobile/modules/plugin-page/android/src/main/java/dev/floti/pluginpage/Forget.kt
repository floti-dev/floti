package dev.floti.pluginpage

import android.annotation.SuppressLint
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.webkit.WebViewCompat

private const val SAYS = "flotiForgotten"
private const val WITHIN_MS = 10_000L

/** Deletes what the page's origin keeps, in the one place that is the origin's: a frame of its own. */
private const val FORGETS = """<!doctype html><script>
(async () => {
  localStorage.clear()
  await Promise.all((await indexedDB.databases()).map(({ name }) => new Promise((done) => {
    const asked = indexedDB.deleteDatabase(name)
    asked.onsuccess = asked.onerror = asked.onblocked = done
  })))
  await Promise.all((await caches.keys()).map((name) => caches.delete(name)))
})().then(() => $SAYS.postMessage('done'), () => $SAYS.postMessage('failed'))
</script>"""

/**
 * Deletes everything pages of `origin` stored. The browser files it under the
 * page that framed them as well, and its own call to delete an origin's knows
 * of no such page, so a frame of that origin does it. Call it on the main thread.
 */
@SuppressLint("RequiresFeature")
internal fun forget(context: Context, origin: String, then: (Boolean) -> Unit) = whenSealed(context) {
  val web = sealedWebView(context)
  val handler = Handler(Looper.getMainLooper())
  var over = false
  val end = { forgotten: Boolean ->
    if (!over) {
      over = true
      handler.removeCallbacksAndMessages(null)
      // Not from within the view's own call.
      handler.post { web.destroy() }
      then(forgotten)
    }
  }
  web.webViewClient = object : WebViewClient() {
    override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest) = when {
      request.isForMainFrame && originOf(request) == WRAPPER ->
        html("<!doctype html><iframe sandbox=\"allow-scripts allow-same-origin\" src=\"$origin/\"></iframe>", "default-src 'none'; frame-src $origin")
      originOf(request) == origin && request.url.encodedPath == "/" ->
        html(FORGETS, "default-src 'none'; script-src 'unsafe-inline'")
      else -> missing()
    }

    override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true

    override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
      end(false)
      return true
    }
  }
  WebViewCompat.addWebMessageListener(web, SAYS, setOf(origin)) { _, message, _, _, _ -> end(message.data == "done") }
  handler.postDelayed({ end(false) }, WITHIN_MS)
  web.loadUrl("$WRAPPER/")
}
