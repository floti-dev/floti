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

/**
 * Deletes what the page's origin keeps, in the one place that is the origin's: a
 * frame of its own. It is every kind of storage the browser gives a page that
 * outlives it, and one that cannot be deleted is a failure of the whole.
 */
private const val FORGETS = """<!doctype html><script>
(async () => {
  localStorage.clear()
  await Promise.all((await indexedDB.databases()).map(({ name }) => new Promise((done, failed) => {
    const asked = indexedDB.deleteDatabase(name)
    asked.onsuccess = done
    asked.onerror = failed
  })))
  await Promise.all((await caches.keys()).map((name) => caches.delete(name)))
  const files = await navigator.storage.getDirectory()
  for await (const name of files.keys()) await files.removeEntry(name, { recursive: true })
  const buckets = navigator.storageBuckets
  if (buckets) await Promise.all((await buckets.keys()).map((name) => buckets.delete(name)))
  if (window.sharedStorage) await sharedStorage.clear()
  // The older file systems, one for each lifetime. A page that may not open one has nothing in it.
  if (window.webkitRequestFileSystem) await Promise.all([0, 1].map((kind) => new Promise((done, failed) => {
    webkitRequestFileSystem(kind, 0, ({ root }) => {
      const reader = root.createReader()
      const more = () => reader.readEntries(async (entries) => {
        if (entries.length === 0) return done()
        for (const entry of entries) {
          await new Promise((gone) => entry.isDirectory ? entry.removeRecursively(gone, failed) : entry.remove(gone, failed))
        }
        more()
      }, failed)
      more()
    }, done)
  })))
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
