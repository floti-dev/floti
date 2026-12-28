import type { JSX, Ref } from 'react'
import { panelKeyLabel } from '@floti/core/types'
import { cn } from '../../lib/cn'
import { isMac } from '../../lib/platform'
import { KeyboardIcon } from '../icons'

export interface PanelKeyListProps {
  /** The `panelKey` setting. */
  panelKey: string
  /** The panel the keys act on, or null while there is none, and only what needs none is listed. */
  panel: string | null
  /** It is in a window of its own, where there is no other to go to or to put it beside. */
  inWindow?: boolean | undefined
  /** It has several tabs, which Ctrl+Tab goes through. */
  tabs?: boolean | undefined
  listRef?: Ref<HTMLDivElement> | undefined
  className?: string | undefined
}

/** The keys that follow the panels' key. Only read: the keyboard stays where it is. */
export function PanelKeyList({ panelKey, panel, inWindow = false, tabs = false, listRef, className }: PanelKeyListProps): JSX.Element {
  const mac = isMac()
  const label = panelKeyLabel(panelKey, mac)
  const tabKeys = tabs ? ([['Next tab', mac ? '⌃ + Tab' : 'Ctrl + Tab'], ['Close tab', mac ? '⌘ + W' : 'Ctrl + W']] as const) : []
  const always = [
    ['Switch session', 'S'],
    ['Send to program', label],
    ['Cancel', 'Esc']
  ] as const
  const rows: readonly (readonly [string, string])[] = panel === null
    ? always
    : inWindow
    ? [
        ['Return', 'F'],
        ['Zoom window', 'Z'],
        ['Go to Floti', '← ↑ ↓ →'],
        ...tabKeys,
        ...always
      ]
    : [
    ['Focus panel', '← ↑ ↓ →'],
    ['Move panel', mac ? '⇧ + arrow' : 'Shift + arrow'],
    ['Resize panel', mac ? '⌥ + arrow' : 'Alt + arrow'],
    ['Split right / below', 'V / H'],
    ['Minimize panel', 'M'],
    ['Minimize others', mac ? '⇧ + M' : 'Shift + M'],
    ['Zoom panel', 'Z'],
    ['Float panel', 'F'],
    ['Close panel', 'X'],
    ...tabKeys,
    ...always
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
