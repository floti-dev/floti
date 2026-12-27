import ExpoModulesCore

struct Page: Record {
  @Field var wrapper: String = ""
  @Field var script: String = ""
  @Field var origin: String = ""
  @Field var headers: [String: String] = [:]
}

final class PluginPageView: ExpoView {
  let onAsked = EventDispatcher()
  let onSaid = EventDispatcher()
  let onStopped = EventDispatcher()

  private(set) var page: SealedPage?

  func open(_ given: Page) {
    if page != nil { return }
    let page = SealedPage(wrapper: given.wrapper, script: given.script, origin: given.origin, headers: given.headers)
    self.page = page
    page.onAsked = { [weak self] id, path in self?.onAsked(["id": id, "path": path]) }
    page.onSaid = { [weak self] id, tapped in self?.onSaid(["id": id, "tapped": tapped]) }
    page.onStopped = { [weak self] in self?.onStopped([:]) }
    Task { [weak self] in
      if let self { await page.open(in: self) }
    }
  }

  deinit {
    // The web view and its page hold each other until it ends.
    if let page { Task { @MainActor in page.end() } }
  }
}
