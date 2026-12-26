package dev.floti.terminal

import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition

class TerminalModule : Module() {
  override fun definition() = ModuleDefinition {
    Name("FlotiTerminal")

    View(TerminalView::class) {
      Events("onRoom", "onTextSize")

      Prop("terminal") { view: TerminalView, terminal: Terminal -> view.open(terminal) }
      Prop("showing") { view: TerminalView, showing: Boolean -> view.showing = showing }
      Prop("fits") { view: TerminalView, fits: Boolean -> view.fits = fits }
      Prop("textSize") { view: TerminalView, size: Float -> view.readAt(size) }

      OnViewDestroys { view: TerminalView -> view.end() }
    }
  }
}
