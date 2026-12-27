import UIKit
import WebKit

/** What the wrapper calls the app by. */
private let app = "flotiApp"

/** Where the wrapper runs: it shares the page's document with what else runs there, and nothing of its own. */
private let apart = WKContentWorld.world(name: "floti-wrapper")

/** The most the wrapper may have said that the app has not taken. */
private let waitingBytes = 64 * 1024 * 1024

/**
 * The port the wrapper speaks through (`AppPort` in
 * `src/plugins/wrapper/wrapper.ts`), as Android's web view gives it one.
 * What crosses here is text, so the bytes go as base64.
 */
private let port = """
(() => {
  const port = {
    onmessage: null,
    postMessage(buffer) {
      const bytes = new Uint8Array(buffer)
      let text = ''
      for (let at = 0; at < bytes.length; at += 0x8000) text += String.fromCharCode.apply(null, bytes.subarray(at, at + 0x8000))
      webkit.messageHandlers.\(app).postMessage(btoa(text))
    }
  }
  Object.defineProperty(window, '\(app)', { value: port })
})();
"""

private let hears = """
const text = atob(message)
const bytes = new Uint8Array(text.length)
for (let at = 0; at < text.length; at++) bytes[at] = text.charCodeAt(at)
\(app).onmessage?.({ data: bytes.buffer })
"""

/**
 * One page, of a plugin or an artifact. Every request it makes is answered by
 * the app, never by the network.
 *
 * WebKit keeps what a frame stores only while the page around it is of the
 * same origin. So the outer page is an empty one of the plugin's own origin,
 * which the plugin's can reach into, and the wrapper that frames it runs in a
 * world of its own: a page has no way to its port, its variables or its calls.
 * What the frame's sandbox forbids is refused here too, as such a page can take
 * its sandbox off.
 */
@MainActor
final class SealedPage: NSObject {
  /** The page asked its origin for a path: `answer` it, by its number. */
  var onAsked: (Int, String) -> Void = { _, _ in }
  /** The wrapper said something: `take` it by its number. With it, when the user last tapped the page, epoch ms, or 0. */
  var onSaid: (Int, Double) -> Void = { _, _ in }
  /** It shows nothing more. */
  var onStopped: () -> Void = {}

  private let wrapper: String
  private let script: String
  private let origin: String
  private let headers: [String: String]
  private var web: WKWebView?
  private var asked: [Int: WKURLSchemeTask] = [:]
  private var lastAsked = 0
  private var said: [Int: Data] = [:]
  private var waiting = 0
  private var lastSaid = 0
  private var tapped = 0.0
  private var loaded = false
  private var ended = false

  /** `wrapper` is the outer page, `script` what runs in it, `origin` the one it may frame, and `headers` go with each answer from there. */
  init(wrapper: String, script: String, origin: String, headers: [String: String]) {
    self.wrapper = wrapper
    self.script = script
    self.origin = origin
    self.headers = headers
  }

  /** Shows it, filling `view`. */
  func open(in view: UIView) async {
    let made = await sealedWebView(pages: self) { content in
      content.addUserScript(WKUserScript(source: port + script, injectionTime: .atDocumentEnd, forMainFrameOnly: true, in: apart))
      content.add(self, contentWorld: apart, name: app)
    }
    guard !ended else { return }
    guard let made else { return stop() }
    web = made
    made.navigationDelegate = self
    made.uiDelegate = self
    let taps = UITapGestureRecognizer(target: self, action: #selector(tap))
    taps.cancelsTouchesInView = false
    taps.delegate = self
    made.addGestureRecognizer(taps)
    made.frame = view.bounds
    made.autoresizingMask = [.flexibleWidth, .flexibleHeight]
    view.addSubview(made)
    if let url = URL(string: outer) { made.load(URLRequest(url: url)) }
  }

  private var outer: String { "\(origin)/" }

  func answer(_ id: Int, _ status: Int, _ contentType: String, _ body: Data) {
    asked.removeValue(forKey: id)?.answer(status, contentType, body, headers: headers)
  }

  func take(_ id: Int) -> Data? {
    let message = said.removeValue(forKey: id)
    waiting -= message?.count ?? 0
    return message
  }

  func send(_ message: Data) {
    web?.callAsyncJavaScript(hears, arguments: ["message": message.base64EncodedString()], in: nil, in: apart)
  }

  func end() {
    ended = true
    said.removeAll()
    waiting = 0
    let left = asked.values
    asked.removeAll()
    for task in left { task.answerMissing() }
    guard let web else { return }
    self.web = nil
    // It holds this one.
    web.configuration.userContentController.removeAllScriptMessageHandlers()
    web.stopLoading()
    web.removeFromSuperview()
  }

  private func stop() {
    if ended { return }
    end()
    onStopped()
  }

  @objc private func tap() {
    tapped = (Date().timeIntervalSince1970 * 1000).rounded()
  }
}

extension SealedPage: WKURLSchemeHandler {
  func webView(_ webView: WKWebView, start task: WKURLSchemeTask) {
    guard !ended, let url = task.request.url, task.request.httpMethod == "GET" else { return task.answerMissing() }
    if url.absoluteString == outer {
      return task.answer(html: wrapper, policy: "default-src 'none'; style-src 'unsafe-inline'; frame-src \(origin); base-uri 'none'; form-action 'none'")
    }
    guard url.isOf(origin) else { return task.answerMissing() }
    lastAsked += 1
    asked[lastAsked] = task
    onAsked(lastAsked, url.encodedPath)
  }

  /** One that is stopped may not be answered. */
  func webView(_ webView: WKWebView, stop task: WKURLSchemeTask) {
    asked = asked.filter { $0.value !== task }
  }
}

extension SealedPage: WKScriptMessageHandler {
  func userContentController(_ content: WKUserContentController, didReceive message: WKScriptMessage) {
    guard
      !ended, message.frameInfo.isMainFrame, let text = message.body as? String, let bytes = Data(base64Encoded: text)
    else { return }
    waiting += bytes.count
    if waiting > waitingBytes { return stop() }
    lastSaid += 1
    said[lastSaid] = bytes
    onSaid(lastSaid, tapped)
  }
}

extension SealedPage: WKNavigationDelegate {
  /** The outer page is loaded once and stays, and the plugin's frame stays on its own origin. */
  func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
    guard let url = action.request.url, let frame = action.targetFrame, !action.shouldPerformDownload else { return .cancel }
    guard frame.isMainFrame else { return url.isOf(origin) ? .allow : .cancel }
    if loaded || url.absoluteString != outer { return .cancel }
    loaded = true
    return .allow
  }

  func webView(_ webView: WKWebView, decidePolicyFor response: WKNavigationResponse) async -> WKNavigationResponsePolicy {
    response.canShowMIMEType ? .allow : .cancel
  }

  func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
    stop()
  }
}

extension SealedPage: WKUIDelegate {
  func webView(
    _ webView: WKWebView, decideMediaCapturePermissionsFor origin: WKSecurityOrigin, initiatedBy frame: WKFrameInfo, type: WKMediaCaptureType
  ) async -> WKPermissionDecision {
    .deny
  }

  func webView(
    _ webView: WKWebView, requestDeviceOrientationAndMotionPermissionFor origin: WKSecurityOrigin, initiatedByFrame frame: WKFrameInfo
  ) async -> WKPermissionDecision {
    .deny
  }
}

extension SealedPage: UIGestureRecognizerDelegate {
  /** The page has every touch as well. */
  func gestureRecognizer(_ one: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool {
    true
  }
}
