import { useCallback, useEffect, useState, type JSX } from 'react'
import { createPortal } from 'react-dom'
import { InWindow, PanelWindowHeader, useOverlayOpen, type MenuLayerPort } from '@floti/ui'
import { desktop } from '../bridge'
import type { PanelView } from './PanelArea'
import { panelWindowName } from './flotiWindows'
import { PanelKeysHelp } from './PanelKeysHelp'
import type { PanelWindow } from './panelWindows'

export interface PanelApartProps {
  at: PanelWindow
  view: PanelView
  panelKey: string
  /** Where the keys' list is drawn over a web page, or null for a panel that shows none. */
  layer: MenuLayerPort | null
  /** Puts it back where it was. */
  onReturn: () => void
}

/** What is round a panel's body in its own window: the header, and the panels' keys. */
export function PanelApart({ at, ...rest }: PanelApartProps): JSX.Element {
  return createPortal(
    <InWindow value={at.view}>
      <Apart name={panelWindowName(at.view)} {...rest} />
    </InWindow>,
    at.header
  )
}

function Apart({ name, view, panelKey, layer, onReturn }: Omit<PanelApartProps, 'at'> & { name: string | undefined }): JSX.Element {
  const { body: _body, ...header } = view
  const [on, setOn] = useState(false)
  const isCovered = useOverlayOpen()
  const say = useCallback(() => {
    if (name !== undefined) desktop.send('panelKeys:usable', isCovered ? { isUsable: false, why: 'overlay', window: name } : { isUsable: true, window: name })
  }, [name, isCovered])
  useEffect(say, [say])
  useEffect(
    () =>
      desktop.on('panelKeys:state', ({ on: isOn, command, window }) => {
        if (window !== name) return
        setOn(isOn)
        // Off with nothing asked: main may have it wrong whether there is anything to act on.
        if (!isOn && command === null) say()
        // Main has done what is the window's own; what is left puts the panel back.
        if (command !== null) onReturn()
      }),
    [name, onReturn, say]
  )
  return (
    <>
      <PanelWindowHeader {...header} onReturn={onReturn} />
      {on && <PanelKeysHelp panelKey={panelKey} panel={view.subject.name} layer={layer} inWindow tabs={view.tabs !== undefined} />}
    </>
  )
}
