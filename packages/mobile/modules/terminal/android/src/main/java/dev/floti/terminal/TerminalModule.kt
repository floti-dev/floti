package dev.floti.terminal

import android.view.HapticFeedbackConstants
import expo.modules.kotlin.functions.Queues
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition

class TerminalModule : Module() {
  override fun definition() = ModuleDefinition {
    Name("FlotiTerminal")

    AsyncFunction("tick") {
      appContext.currentActivity?.window?.decorView?.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
      Unit
    }.runOnQueue(Queues.MAIN)

    Function("wear") { ground: Int, text: Int, cursor: Int, selection: Int -> Core.look(ground, text, cursor, selection) }

    View(TerminalView::class) {
      Events("onRoom", "onTextSize", "onTyped", "onPaste", "onWheel", "onSelects", "onLink")

      Prop("terminal") { view: TerminalView, terminal: Terminal -> view.open(terminal) }
      Prop("showing") { view: TerminalView, showing: Boolean -> view.showing = showing }
      Prop("types") { view: TerminalView, types: Boolean -> view.types = types }
      Prop("corrects") { view: TerminalView, corrects: Boolean -> view.keyboard.corrects = corrects }
      Prop("covered") { view: TerminalView, covered: Float -> view.cover(covered) }
      Prop("rests") { view: TerminalView, rests: Float -> view.rests = rests }
      Prop("fits") { view: TerminalView, fits: Boolean -> view.fits = fits }
      Prop("textSize") { view: TerminalView, size: Float -> view.readAt(size) }

      AsyncFunction("forget") { view: TerminalView -> view.typedElsewhere() }
      AsyncFunction("unselect") { view: TerminalView -> view.unselect() }

      OnViewDestroys { view: TerminalView -> view.end() }
    }
  }
}
