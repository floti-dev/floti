import type { PanelWindowPlace } from '../../../../shared/panelWindows'
import type { PanelBodies } from './panelBody'
import { openPanelWindow, type PanelWindow } from './panelWindows'

/** What a development build has on `window.panelWindow`, for `drive-dev.mjs eval`. */
export interface PanelWindowCommand {
  /** Moves a panel to a window of its own: the one in focus, or the one with this `data-panel`. False when main refuses. */
  out: (id?: string, place?: Partial<PanelWindowPlace>) => Promise<boolean>
  /** Brings one back, or every one. */
  back: (id?: string) => void
}

/** Moving a panel by hand, in development, until a button of the panel's does it. Returns what takes the command away. */
export function installPanelWindowCommand(bodies: PanelBodies): () => void {
  const open = new Map<string, PanelWindow>()
  const command: PanelWindowCommand = {
    async out(id, place) {
      const panel = document.querySelector<HTMLElement>(id === undefined ? '[data-panel-focused]' : `[data-panel="${CSS.escape(id)}"]`)
      const which = panel?.dataset['panel']
      if (panel === null || which === undefined || open.has(which)) return false
      const opened = await openPanelWindow(panel.getAttribute('aria-label') ?? 'Floti', { bounds: null, state: 'normal', ...place }, () => {
        open.delete(which)
        bodies.bringBack(which)
      })
      if (opened === null) return false
      open.set(which, opened)
      bodies.sendTo(which, opened.slot, opened.close)
      opened.show()
      return true
    },
    back(id) {
      for (const [which, opened] of [...open]) if (id === undefined || which === id) opened.close()
    }
  }
  const at = window as Window & { panelWindow?: PanelWindowCommand }
  at.panelWindow = command
  return () => {
    command.back()
    delete at.panelWindow
  }
}
