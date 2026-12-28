package dev.floti.pluginpage

import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.ApplicationInfo
import android.content.res.Configuration
import android.graphics.Color
import android.view.ContextThemeWrapper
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
import androidx.appcompat.app.AppCompatDelegate
import androidx.webkit.ProxyConfig
import androidx.webkit.ProxyController
import androidx.webkit.WebViewFeature
import java.io.ByteArrayInputStream

/** The app's own page, which holds the one shown in a frame. No page's origin can be this one: theirs have a label more. */
internal const val WRAPPER = "https://floti-wrapper.invalid"

private const val POLICY = "Content-Security-Policy"

/** What a page may do that was given no policy: nothing. */
private val NOTHING = mapOf(POLICY to "default-src 'none'")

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

/**
 * `context` as light or dark as the user has the app, which React Native's
 * `Appearance.setColorScheme` tells AppCompat. A WebView's pages are otherwise
 * told what the phone is. It is left as it is where the app follows the phone.
 */
private fun inLookOfApp(context: Context): Context {
  val (night, theme) = when (AppCompatDelegate.getDefaultNightMode()) {
    AppCompatDelegate.MODE_NIGHT_YES -> Configuration.UI_MODE_NIGHT_YES to android.R.style.Theme_Material_NoActionBar
    AppCompatDelegate.MODE_NIGHT_NO -> Configuration.UI_MODE_NIGHT_NO to android.R.style.Theme_Material_Light_NoActionBar
    else -> return context
  }
  return ContextThemeWrapper(context, theme).apply {
    applyOverrideConfiguration(Configuration().apply { uiMode = night })
  }
}

/** A WebView that keeps to what its client answers, as `made`. */
@SuppressLint("SetJavaScriptEnabled")
internal fun sealedWebView(context: Context, made: (Context) -> WebView = ::WebView): WebView {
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
  return made(inLookOfApp(context)).apply {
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

internal fun missing() = response(404, "text/plain; charset=utf-8", "Not found".toByteArray(), NOTHING)

/** The answer to what is not the page's own. A frame that asked for it stays on the page it shows. */
internal fun nowhere() = response(204, "text/plain; charset=utf-8", ByteArray(0), NOTHING)

internal fun html(page: String, policy: String) =
  response(200, "text/html; charset=utf-8", page.toByteArray(), mapOf(POLICY to policy))

/** `given` are the page's own headers, its policy among them. None takes the place of one that is here. */
internal fun response(status: Int, contentType: String, body: ByteArray, given: Map<String, String>): WebResourceResponse {
  // It takes no redirect, and a page is given none.
  val code = if (status in 200..299 || status in 400..599) status else 404
  val headers = NOTHING + given + mapOf(
    "X-Content-Type-Options" to "nosniff",
    "Cache-Control" to "no-store",
    // Once it is off the browser takes no page's word to turn it on.
    "X-DNS-Prefetch-Control" to "off"
  )
  val type = contentType.substringBefore(';').trim()
  val charset = contentType.substringAfter("charset=", "").trim().ifEmpty { null }
  return WebResourceResponse(type, charset, code, if (code < 300) "OK" else "Refused", headers, ByteArrayInputStream(body))
}
