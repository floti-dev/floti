package dev.floti.pluginpage

import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.ApplicationInfo
import android.graphics.Color
import android.view.View
import android.webkit.CookieManager
import android.webkit.PermissionRequest
import android.webkit.ServiceWorkerClient
import android.webkit.ServiceWorkerController
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import androidx.webkit.ProxyConfig
import androidx.webkit.ProxyController
import androidx.webkit.WebViewFeature
import java.io.ByteArrayInputStream

/** The app's own page, which holds the plugin's in a frame. No plugin's origin can be this one: theirs have a label more. */
internal const val WRAPPER = "https://floti-wrapper.invalid"

/** What a plugin's page may do: the desktop's policy, word for word (`main/plugins/protocol.ts`). */
internal const val PLUGIN_CSP =
  "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; " +
    "font-src 'self' data:; media-src 'self' blob:; worker-src 'self'; connect-src 'none'; frame-src 'none'; " +
    "object-src 'none'; form-action 'none'; base-uri 'none'"

/** Whether this WebView can be closed off as one that holds a plugin's page has to be. */
internal val supported: Boolean by lazy {
  listOf(
    WebViewFeature.WEB_MESSAGE_LISTENER,
    WebViewFeature.WEB_MESSAGE_ARRAY_BUFFER,
    WebViewFeature.PROXY_OVERRIDE
  ).all(WebViewFeature::isFeatureSupported)
}

/**
 * Runs `then` once no WebView of the app can open a TCP connection. A page can
 * ask for one its policy says nothing of, as with `preconnect`: each goes
 * to a proxy that is not there, on a port no app may listen on. A peer
 * connection's UDP goes past a proxy, and no setting of a WebView stops it.
 */
@SuppressLint("RequiresFeature")
internal fun whenSealed(context: Context, then: () -> Unit) {
  val nowhere = ProxyConfig.Builder().addProxyRule("127.0.0.1:1").removeImplicitRules().build()
  ProxyController.getInstance().setProxyOverride(nowhere, context.mainExecutor) { then() }
}

/** A WebView that keeps to what its client answers. */
@SuppressLint("SetJavaScriptEnabled")
internal fun sealedWebView(context: Context): WebView {
  val debuggable = context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0
  WebView.setWebContentsDebuggingEnabled(debuggable)
  // Cookies are by site, and the plugins' origins are all of one.
  CookieManager.getInstance().setAcceptCookie(false)
  // What a service worker asks for goes past the view's own client.
  ServiceWorkerController.getInstance().run {
    serviceWorkerWebSettings.run {
      allowContentAccess = false
      allowFileAccess = false
      blockNetworkLoads = true
    }
    setServiceWorkerClient(object : ServiceWorkerClient() {
      override fun shouldInterceptRequest(request: WebResourceRequest) = missing()
    })
  }
  return WebView(context).apply {
    setBackgroundColor(Color.TRANSPARENT)
    overScrollMode = View.OVER_SCROLL_NEVER
    settings.run {
      javaScriptEnabled = true
      domStorageEnabled = true
      allowFileAccess = false
      allowContentAccess = false
      mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
      setSupportMultipleWindows(false)
      javaScriptCanOpenWindowsAutomatically = false
      setGeolocationEnabled(false)
      setSupportZoom(false)
      cacheMode = WebSettings.LOAD_NO_CACHE
      blockNetworkLoads = true
      // It would send what it is shown to be checked.
      safeBrowsingEnabled = false
      textZoom = 100
    }
    webChromeClient = object : WebChromeClient() {
      override fun onPermissionRequest(request: PermissionRequest) = request.deny()
    }
  }
}

internal fun originOf(request: WebResourceRequest) = "${request.url.scheme}://${request.url.encodedAuthority}"

internal fun missing() = response(404, "text/plain; charset=utf-8", "Not found".toByteArray(), PLUGIN_CSP)

internal fun html(page: String, policy: String) = response(200, "text/html; charset=utf-8", page.toByteArray(), policy)

internal fun response(status: Int, contentType: String, body: ByteArray, policy: String): WebResourceResponse {
  // It takes no redirect, and a page is given none.
  val given = if (status in 200..299 || status in 400..599) status else 404
  val headers = mapOf(
    "Content-Security-Policy" to policy,
    "X-Content-Type-Options" to "nosniff",
    "Cache-Control" to "no-store",
    // Once it is off the browser takes no page's word to turn it on.
    "X-DNS-Prefetch-Control" to "off"
  )
  val type = contentType.substringBefore(';').trim()
  val charset = contentType.substringAfter("charset=", "").trim().ifEmpty { null }
  return WebResourceResponse(type, charset, given, if (given < 300) "OK" else "Refused", headers, ByteArrayInputStream(body))
}
