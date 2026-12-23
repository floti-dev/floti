package dev.floti.pluginpage

import expo.modules.kotlin.Promise
import expo.modules.kotlin.exception.Exceptions
import expo.modules.kotlin.functions.Queues
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition

class PluginPageModule : Module() {
  private val context get() = appContext.reactContext ?: throw Exceptions.ReactContextLost()
  private val homeScreen get() = HomeScreen(context)

  override fun definition() = ModuleDefinition {
    Name("FlotiPluginPage")

    Constant("supported") { supported }

    AsyncFunction("forget") { origin: String, promise: Promise ->
      if (supported) forget(context, origin) { promise.resolve(it) } else promise.resolve(true)
    }.runOnQueue(Queues.MAIN)

    AsyncFunction("glyph") { address: String, side: Int -> glyph(address, side)?.let(::asAddress) }

    AsyncFunction("canPin") { homeScreen.takes }
    AsyncFunction("pin") { link: String, label: String, icon: String?, color: Int, ground: Int ->
      homeScreen.pin(link, label, icon, color, ground)
    }
    AsyncFunction("pinned") { homeScreen.pinned() }
    AsyncFunction("disable") { links: List<String>, why: String -> homeScreen.disable(links, why) }

    View(PluginPageView::class) {
      Events("onAsked", "onSaid", "onStopped")

      Prop("page") { view: PluginPageView, page: Page -> view.open(page) }

      AsyncFunction("answer") { view: PluginPageView, id: Int, status: Int, contentType: String, body: ByteArray ->
        view.answer(id, status, contentType, body)
      }
      AsyncFunction("take") { view: PluginPageView, id: Int -> view.take(id) }
      AsyncFunction("send") { view: PluginPageView, message: ByteArray -> view.send(message) }

      OnViewDestroys { view: PluginPageView -> view.end() }
    }
  }
}
