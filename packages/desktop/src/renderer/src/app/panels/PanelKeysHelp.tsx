import { useEffect, useLayoutEffect, useRef, useState, type JSX } from 'react'
import { PanelKeyList, type MenuLayerPort } from '@floti/ui'

/** How long the next key may take before the list of them shows. */
export const LIST_AFTER_MS = 500

export interface PanelKeysHelpProps {
  panelKey: string
  /** The panel in focus, by its name, or null while there is none to act on. */
  panel: string | null
  /** Where it is drawn over a web page, which paints over all of the window. Null while there is none on show. */
  layer: MenuLayerPort | null
  /** It is for a panel in a window of its own. */
  inWindow?: boolean | undefined
  /** The pixels at the bottom that the strip of the minimized panels takes. */
  strip?: number | undefined
  /** It has several tabs. */
  tabs?: boolean | undefined
}

/** The list of the panels' keys, for who waits after the first one. Mounted while the next key is the panels'. */
export function PanelKeysHelp({ panelKey, panel, layer, inWindow, strip = 0, tabs }: PanelKeysHelpProps): JSX.Element | null {
  const [isDue, setIsDue] = useState(false)
  const list = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const timer = setTimeout(() => setIsDue(true), LIST_AFTER_MS)
    return () => clearTimeout(timer)
  }, [])
  useLayoutEffect(() => {
    if (!isDue || layer === null || list.current === null) return undefined
    const { x, y, width, height } = list.current.getBoundingClientRect()
    const drawn = layer.openKeys({ kind: 'keys', panelKey, panel, ...(inWindow && { inWindow }), ...(tabs && { tabs }) }, { x, y, width, height })
    return () => drawn.close()
  }, [isDue, layer, panelKey, panel, inWindow, tabs])
  if (!isDue) return null
  return (
    <div className="pointer-events-none absolute right-3 z-40" style={{ bottom: strip + 8 }}>
      <PanelKeyList listRef={list} panelKey={panelKey} panel={panel} inWindow={inWindow} tabs={tabs} />
    </div>
  )
}
