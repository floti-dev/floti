import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import {
  focusedPanel,
  focusPanel,
  neighbourAt,
  paneId,
  panelsOf,
  resizePanels,
  zoomPanel,
  type Arrangement,
  type PaneEdge
} from '@floti/core/types'
import { nudged, overlayOpen } from '@floti/ui'
import type { PanelCommand } from '../../../../shared/panelKeys'
import { desktop } from '../bridge'
import { movedToward } from './PanelArea'

/** How far one press of a key sizes a panel, in pixels. */
export const SIZE_STEP = 40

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

/** The arrangement with the keyboard in the panel on that side of the one in focus. */
function wentToward(now: Arrangement, id: string, edge: PaneEdge): Arrangement {
  const group = now.tiled.groups.find((each) => each.activeId === id)
  const next = group === undefined ? null : neighbourAt(now.tiled, group.id, edge)
  const to = now.tiled.groups.find((each) => each.id === next)?.activeId
  return to == null ? now : focusPanel(now, to)
}

function sizedToward(now: Arrangement, id: string, edge: PaneEdge, gap: number): Arrangement {
  const grid = document.querySelector('[data-pane-grid]')
  const group = now.tiled.groups.find((each) => each.activeId === id)
  if (grid === null || group === undefined || now.zoomed !== null) return now
  const box = { width: grid.clientWidth, height: grid.clientHeight, gap: Math.max(1, gap) }
  const sized = nudged(now.tiled.root, group.id, edge, SIZE_STEP, box)
  return sized === null ? now : resizePanels(now, sized.path, sized.sizes)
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
      else if (isOn && !isUsable) desktop.send('panels:leave')
    }
  })
  useEffect(() => desktop.on('panels:keys', ({ on: isOn, command }) => hear.current(command, isOn)), [])

  return { on, split, endSplit: useCallback(() => setSplit(null), []) }
}
