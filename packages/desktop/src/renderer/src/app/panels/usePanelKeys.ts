import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { focusedPanel, paneId, setAside, setOthersAside, tiledPanels, zoomPanel, type Arrangement } from '@floti/core/types'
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
  /** Gives a panel a window of its own. */
  float: (id: string) => void
  /** Gives the keyboard to the panel in focus, once what changed with it is drawn. */
  keyboardToPanel: () => void
  /** Asks what to open on a side of the panel in focus. */
  onSplit: (edge: 'right' | 'bottom') => void
  /** The space between panels, in pixels. */
  gap: number
}

export interface PanelKeys {
  /** The next key is the panels'. */
  on: boolean
  /** There is a panel for them to act on: without one only the switcher opens. */
  hasPanel: boolean
}

/** Does what the panels' keys say, which main takes from whatever has the keyboard (`main/panelKeys.ts`). */
export function usePanelKeys(deps: PanelKeysDeps): PanelKeys {
  const [on, setOn] = useState(false)

  const run = (command: PanelCommand): void => {
    const { onShow, commit, close, float, keyboardToPanel, onSplit, gap } = deps
    const inFocus = focusedPanel(onShow)
    // Those two need no panel, and are the switcher's (`useSwitcher`).
    if (inFocus === null || command.do === 'switch' || command.do === 'cycle') return
    if (command.do === 'split') {
      onSplit(command.edge)
      return
    }
    if (command.do === 'float') {
      float(paneId(inFocus))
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
            return tiledPanels(now).length === 1 ? now : movedToward(now, ref, command.edge)
          case 'size':
            return sizedToward(now, id, command.edge, gap)
          case 'minimize':
            return setAside(now, id)
          case 'minimizeOthers':
            return setOthersAside(now, id)
          case 'zoom':
            return tiledPanels(now).length === 1 ? now : zoomPanel(now, id)
        }
      })
    keyboardToPanel()
  }

  // Told beforehand: while there is nothing to act on main takes only the switcher's keys, and under a dialog none.
  const isOverlaid = useOverlayOpen()
  const why = deps.covered ? 'page' : isOverlaid ? 'overlay' : focusedPanel(deps.onShow) === null ? 'no-panel' : undefined
  const isUsable = why === undefined
  const say = useCallback(() => desktop.send('panelKeys:usable', why === undefined ? { isUsable: true } : { isUsable: false, why }), [why])
  useEffect(say, [say])

  const hear = useRef<(command: PanelCommand | null, isOn: boolean) => void>(() => undefined)
  useLayoutEffect(() => {
    hear.current = (command, isOn) => {
      // Off with nothing asked: main may have it wrong whether there is anything to act on.
      if (!isOn && command === null) say()
      const isOpen = !overlayOpen()
      // Drawn, and the keyboard given, before this returns: the next key finds the panel that is marked.
      flushSync(() => {
        setOn(isOn && isOpen)
        if (isOpen && isUsable && command !== null) run(command)
      })
    }
  })
  useEffect(
    () =>
      desktop.on('panelKeys:state', ({ on: isOn, command, window }) => {
        // A panel's own window hears of its own (`PanelApart.tsx`).
        if (window === undefined) hear.current(command, isOn)
      }),
    []
  )

  return { on, hasPanel: isUsable }
}
