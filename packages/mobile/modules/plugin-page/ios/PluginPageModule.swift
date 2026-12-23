import ExpoModulesCore

public final class PluginPageModule: Module {
  @MainActor private lazy var glyphs = Glyphs()

  public func definition() -> ModuleDefinition {
    Name("FlotiPluginPage")

    Constant("supported") { true }

    AsyncFunction("forget") { (origin: String) in await forget(origin) }

    AsyncFunction("glyph") { (address: String, side: Int) in await self.glyphs.draw(address, side: side) }

    // An iPhone lets no app put a page on its home screen.
    AsyncFunction("canPin") { false }
    AsyncFunction("pin") { (_: String, _: String, _: String?, _: Int, _: Int) in false }
    AsyncFunction("pinned") { [String]() }
    AsyncFunction("disable") { (_: [String], _: String) in }

    View(PluginPageView.self) {
      Events("onAsked", "onSaid", "onStopped")

      Prop("page") { (view: PluginPageView, page: Page) in view.open(page) }

      // Expo calls a view's functions on the main thread.
      AsyncFunction("answer") { (view: PluginPageView, id: Int, status: Int, contentType: String, body: Data) in
        MainActor.assumeIsolated { view.page?.answer(id, status, contentType, body) }
      }
      AsyncFunction("take") { (view: PluginPageView, id: Int) in MainActor.assumeIsolated { view.page?.take(id) } }
      AsyncFunction("send") { (view: PluginPageView, message: Data) in MainActor.assumeIsolated { view.page?.send(message) } }
    }
  }
}
