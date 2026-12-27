import Foundation
import WebKit

/** Every page has an origin of this scheme (`src/plugins/address.ts`, `src/artifacts/address.ts`), whose requests come to the app and never to the network. */
let pluginScheme = "floti-plugin"

private let policyHeader = "Content-Security-Policy"

/** What a page may do that was given no policy: nothing. */
private let nothing = [policyHeader: "default-src 'none'"]

/** Blocks every load but the ones the app answers and what a page has within itself, whatever a page's policy says of it. */
private let nothingElse = """
[
  {"trigger": {"url-filter": ".*"}, "action": {"type": "block"}},
  {"trigger": {"url-filter": "^\(pluginScheme)://"}, "action": {"type": "ignore-previous-rules"}},
  {"trigger": {"url-filter": "^data:"}, "action": {"type": "ignore-previous-rules"}},
  {"trigger": {"url-filter": "^blob:"}, "action": {"type": "ignore-previous-rules"}}
]
"""

/** A web view that reaches nothing but `pages`, and keeps what they store where there are some. Null when it cannot be closed off. */
@MainActor
func sealedWebView(pages: WKURLSchemeHandler?, more: (WKUserContentController) -> Void = { _ in }) async -> WKWebView? {
  guard
    let store = WKContentRuleListStore.default(),
    let rules = try? await store.compileContentRuleList(forIdentifier: "floti-sealed", encodedContentRuleList: nothingElse)
  else { return nil }
  let configuration = WKWebViewConfiguration()
  configuration.userContentController.add(rules)
  configuration.websiteDataStore = pages != nil ? .default() : .nonPersistent()
  configuration.preferences.javaScriptCanOpenWindowsAutomatically = false
  configuration.allowsInlineMediaPlayback = true
  configuration.dataDetectorTypes = []
  if let pages { configuration.setURLSchemeHandler(pages, forURLScheme: pluginScheme) }
  more(configuration.userContentController)
  let web = WKWebView(frame: .zero, configuration: configuration)
  web.isOpaque = false
  web.backgroundColor = .clear
  web.allowsLinkPreview = false
  web.allowsBackForwardNavigationGestures = false
  web.scrollView.backgroundColor = .clear
  web.scrollView.contentInsetAdjustmentBehavior = .never
  web.scrollView.bounces = false
  #if DEBUG
  web.isInspectable = true
  #endif
  return web
}

extension URL {
  /** Whether it is of `origin`, which has no port and no user. */
  func isOf(_ origin: String) -> Bool {
    absoluteString == origin || absoluteString.hasPrefix(origin + "/")
  }

  /** As the address has it, percent-encoded, from its first `/`. */
  var encodedPath: String {
    let path = URLComponents(url: self, resolvingAgainstBaseURL: false)?.percentEncodedPath ?? ""
    return path.isEmpty ? "/" : path
  }
}

/** One request of a page's, until it is answered. */
extension WKURLSchemeTask {
  /** `given` are the page's own headers, its policy among them. None takes the place of one that is here. */
  func answer(_ status: Int, _ contentType: String, _ body: Data, headers given: [String: String]) {
    guard let url = request.url else { return }
    // It is given no redirect.
    let code = (200...299).contains(status) || (400...599).contains(status) ? status : 404
    let always = [
      "Content-Type": contentType,
      "Content-Length": String(body.count),
      "X-Content-Type-Options": "nosniff",
      "Cache-Control": "no-store",
      "X-DNS-Prefetch-Control": "off"
    ]
    let headers = nothing.merging(given) { $1 }.merging(always) { $1 }
    guard let response = HTTPURLResponse(url: url, statusCode: code, httpVersion: "HTTP/1.1", headerFields: headers) else { return }
    didReceive(response)
    didReceive(body)
    didFinish()
  }

  func answer(html: String, policy: String) {
    answer(200, "text/html; charset=utf-8", Data(html.utf8), headers: [policyHeader: policy])
  }

  func answerMissing() {
    answer(404, "text/plain; charset=utf-8", Data("Not found".utf8), headers: nothing)
  }
}
