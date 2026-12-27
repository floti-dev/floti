import type { JSX, Ref } from 'react'
import { panelKeyLabel } from '@floti/core/types'
import { cn } from '../../lib/cn'
import { isMac } from '../../lib/platform'
import { KeyboardIcon } from '../icons'

export interface PanelKeyListProps {
  /** The `panelKey` setting. */
  panelKey: string
  /** The panel the keys act on. */
  panel: string
  /** It is in a window of its own, where there is no other to go to or to put it beside. */
  inWindow?: boolean | undefined
  listRef?: Ref<HTMLDivElement> | undefined
  className?: string | undefined
}

/** The keys that follow the panels' key. Only read: the keyboard stays where it is. */
export function PanelKeyList({ panelKey, panel, inWindow = false, listRef, className }: PanelKeyListProps): JSX.Element {
  const mac = isMac()
  const label = panelKeyLabel(panelKey, mac)
  const rows: readonly (readonly [string, string])[] = inWindow
    ? [
        ['Return', 'F'],
        ['Zoom window', 'Z'],
        ['Go to Floti', '← ↑ ↓ →'],
        ['Send to program', label],
        ['Cancel', 'Esc']
      ]
    : [
    ['Focus panel', '← ↑ ↓ →'],
    ['Move panel', mac ? '⇧ + arrow' : 'Shift + arrow'],
    ['Resize panel', mac ? '⌥ + arrow' : 'Alt + arrow'],
    ['Split right / below', 'V / H'],
    ['Zoom panel', 'Z'],
    ['Float panel', 'F'],
    ['Close panel', 'X'],
    ['Send to program', label],
    ['Cancel', 'Esc']
  ]
  return (
    <div ref={listRef} role="status" data-panel-keys className={cn('popup w-[250px] px-3 py-2 text-fg', className)}>
      <div className="mb-1 flex h-7 items-center gap-2 border-b border-border pb-1">
        <KeyboardIcon width={16} height={16} className="shrink-0 text-fg-muted" />
        <span className="shrink-0 text-strong">{label}</span>
        <span className="ml-auto min-w-0 truncate text-secondary text-fg-muted">{panel}</span>
      </div>
      <dl>
        {rows.map(([what, key]) => (
          <div key={what} className="flex h-[22px] items-center justify-between gap-3 text-secondary">
            <dt className="text-fg-muted">{what}</dt>
            <dd className="font-mono">{key}</dd>
          </div>
        ))}
      </dl>
    </div>
  )
}
