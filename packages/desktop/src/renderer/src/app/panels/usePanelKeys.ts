import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { focusedPanel, paneId, standingPanels, toggleFloat, zoomPanel, type Arrangement } from '@floti/core/types'
import { overlayOpen, useOverlayOpen } from '@floti/ui'
import type { PanelCommand } from '../../../../shared/panelKeys'
import { desktop } from '../bridge'
import { movedToward, sizedToward, wentToward } from './panelMoves'

export interface PanelKeysDeps {
  onShow: Arrangement
  /** Whether a page stands over the panels. */
  covered: boolean
  commit: (op: (arrangement: Arrangement) => Arrangement) => void
  close: (id: string) => void
  /** Gives the keyboard to the panel in focus, once what changed with it is drawn. */
  keyboardToPanel: () => void
  /** The space between panels, in pixels. */
  gap: number
}

export interface PanelKeys {
  /** The next key is the panels'. */
  on: boolean
  /** The side of the panel in focus that something is being chosen for, and the header to hang the choice from. */
  split: { edge: 'right' | 'bottom'; header: HTMLElement } | null
  endSplit: () => void
}

/** Does what the panels' keys say, which main takes from whatever has the keyboard (`main/panelKeys.ts`). */
export function usePanelKeys(deps: PanelKeysDeps): PanelKeys {
  const [on, setOn] = useState(false)
  const [split, setSplit] = useState<PanelKeys['split']>(null)

  const run = (command: PanelCommand): void => {
    const { onShow, commit, close, keyboardToPanel, gap } = deps
    const inFocus = focusedPanel(onShow)
    if (inFocus === null) return
    if (command.do === 'split') {
      const header = document.querySelector<HTMLElement>('[data-panel-focused] [data-panel-header]')
      if (header !== null) setSplit({ edge: command.edge, header })
      return
    }
    if (command.do === 'restore') {
      // Escape only leaves the keys while nothing is zoomed, and the keyboard is where it was.
      if (onShow.zoomed === null) return
      commit((now) => (now.zoomed === null ? now : zoomPanel(now, now.zoomed)))
    } else if (command.do === 'close') close(paneId(inFocus))
    else
      // Keys come faster than what they change is drawn, so each acts on what the last one left.
      commit((now) => {
        const ref = focusedPanel(now)
        if (ref === null) return now
        const id = paneId(ref)
        switch (command.do) {
          case 'go':
            return wentToward(now, id, command.edge)
          case 'move':
            return standingPanels(now).length === 1 ? now : movedToward(now, ref, command.edge)
          case 'size':
            return sizedToward(now, id, command.edge, gap)
          case 'zoom':
            return standingPanels(now).length === 1 ? now : zoomPanel(now, id)
          case 'float':
            return toggleFloat(now, id)
        }
      })
    keyboardToPanel()
  }

  // Told beforehand: while there is nothing to act on, main leaves the key to whatever has the keyboard.
  const isOverlaid = useOverlayOpen()
  const isUsable = !deps.covered && !isOverlaid && focusedPanel(deps.onShow) !== null
  useEffect(() => desktop.send('panelKeys:usable', isUsable), [isUsable])

  const hear = useRef<(command: PanelCommand | null, isOn: boolean) => void>(() => undefined)
  useLayoutEffect(() => {
    hear.current = (command, isOn) => {
      const canAct = isUsable && !overlayOpen()
      // Drawn, and the keyboard given, before this returns: the next key finds the panel that is marked.
      flushSync(() => {
        setOn(isOn && canAct)
        if (canAct && command !== null) run(command)
      })
    }
  })
  useEffect(() => desktop.on('panelKeys:state', ({ on: isOn, command }) => hear.current(command, isOn)), [])

  return { on, split, endSplit: useCallback(() => setSplit(null), []) }
}
