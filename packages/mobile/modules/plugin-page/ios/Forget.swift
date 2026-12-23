import Foundation
import WebKit

private let says = "flotiForgotten"
private let within: UInt64 = 10_000_000_000

/**
 * Deletes what the page's origin keeps, as a page of that origin. It is every kind of
 * storage WebKit gives a page that outlives it, and one that cannot be deleted
 * is a failure of the whole.
 */
private let forgets = """
<!doctype html><script>
(async () => {
  localStorage.clear()
  await Promise.all((await indexedDB.databases()).map(({ name }) => new Promise((done, failed) => {
    const asked = indexedDB.deleteDatabase(name)
    asked.onsuccess = done
    asked.onerror = failed
  })))
  if (window.caches) await Promise.all((await caches.keys()).map((name) => caches.delete(name)))
  if (navigator.storage?.getDirectory) {
    const files = await navigator.storage.getDirectory()
    for await (const name of files.keys()) await files.removeEntry(name, { recursive: true })
  }
})().then(
  () => webkit.messageHandlers.\(says).postMessage('done'),
  () => webkit.messageHandlers.\(says).postMessage('failed')
)
</script>
"""

/**
 * Deletes everything pages of `origin` stored, and answers whether it did.
 * WebKit's own call to delete a site's goes by its name for the site, which may
 * be shared, so a page of that origin does it.
 */
@MainActor
func forget(_ origin: String) async -> Bool {
  await Forgetting(origin).done()
}

@MainActor
private final class Forgetting: NSObject, WKURLSchemeHandler, WKScriptMessageHandler, WKNavigationDelegate {
  private let origin: String
  private var web: WKWebView?
  private var answer: CheckedContinuation<Bool, Never>?

  init(_ origin: String) {
    self.origin = origin
  }

  func done() async -> Bool {
    let made = await sealedWebView(pages: self) { $0.add(self, name: says) }
    guard let made, let url = URL(string: "\(origin)/") else { return false }
    web = made
    made.navigationDelegate = self
    let limit = Task {
      try await Task.sleep(nanoseconds: within)
      end(false)
    }
    let forgotten = await withCheckedContinuation { continuation in
      answer = continuation
      made.load(URLRequest(url: url))
    }
    limit.cancel()
    made.configuration.userContentController.removeAllScriptMessageHandlers()
    web = nil
    return forgotten
  }

  private func end(_ forgotten: Bool) {
    answer?.resume(returning: forgotten)
    answer = nil
  }

  func webView(_ webView: WKWebView, start task: WKURLSchemeTask) {
    guard task.request.url?.absoluteString == "\(origin)/" else { return task.answerMissing() }
    task.answer(html: forgets, policy: "default-src 'none'; script-src 'unsafe-inline'")
  }

  func webView(_ webView: WKWebView, stop task: WKURLSchemeTask) {}

  func userContentController(_ content: WKUserContentController, didReceive message: WKScriptMessage) {
    end(message.body as? String == "done")
  }

  func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
    end(false)
  }
}
