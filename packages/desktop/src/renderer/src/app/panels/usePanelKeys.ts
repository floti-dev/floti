import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { focusedPanel, paneId, panelsOf, toggleFloat, zoomPanel, type Arrangement } from '@floti/core/types'
import { overlayOpen } from '@floti/ui'
import type { PanelCommand } from '../../../../shared/panelKeys'
import { desktop } from '../bridge'
import { movedToward, sizedToward, wentToward } from './panelMoves'

export interface PanelKeysDeps {
  onShow: Arrangement
  /** Whether a page stands over the panels. */
  covered: boolean
  commit: (op: (arrangement: Arrangement) => Arrangement) => void
  close: (id: string) => void
  /** Gives the keyboard to the panel in focus. */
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
    if (command.do === 'close') close(paneId(inFocus))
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
            return panelsOf(now).length === 1 ? now : movedToward(now, ref, command.edge)
          case 'size':
            return sizedToward(now, id, command.edge, gap)
          case 'zoom':
            return panelsOf(now).length === 1 ? now : zoomPanel(now, id)
          case 'float':
            return toggleFloat(now, id)
        }
      })
    keyboardToPanel()
  }

  const hear = useRef<(command: PanelCommand | null, isOn: boolean) => void>(() => undefined)
  useLayoutEffect(() => {
    hear.current = (command, isOn) => {
      const isUsable = !deps.covered && !overlayOpen() && focusedPanel(deps.onShow) !== null
      setOn(isOn && isUsable)
      if (isUsable && command !== null) run(command)
      else if (isOn && !isUsable) desktop.send('panelKeys:leave')
    }
  })
  useEffect(() => desktop.on('panelKeys:state', ({ on: isOn, command }) => hear.current(command, isOn)), [])

  return { on, split, endSplit: useCallback(() => setSplit(null), []) }
}
