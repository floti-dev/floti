import { useEffect, useState, type JSX } from 'react'
import { InWindow, isElement, Menu, windowOf, type MenuEntry, type OwnWindow } from '@floti/ui'
import type { TextCommand, TextMenuAct, TextMenuAsk } from '../../../shared/textMenu'
import { desktop } from './bridge'
import { eachWindow, panelWindowName } from './panels/flotiWindows'

const LABELS: Record<TextCommand, string> = { cut: 'Cut', copy: 'Copy', paste: 'Paste', selectAll: 'Select all' }

interface Open {
  ask: TextMenuAsk
  view: OwnWindow
  at: { x: number; y: number }
}

/** Each row's id is what choosing it does. */
const row = (label: string, act: TextMenuAct): MenuEntry => ({ kind: 'item', id: JSON.stringify(act), label })

function rowsOf({ misspelled, suggestions, commands }: TextMenuAsk): MenuEntry[] {
  const groups: MenuEntry[][] = [
    suggestions.map((word) => row(word, { do: 'replace', word })),
    misspelled === null ? [] : [row('Add to dictionary', { do: 'learn', word: misspelled })],
    commands.map((command) => row(LABELS[command], { do: command }))
  ]
  return groups
    .filter((group) => group.length > 0)
    .flatMap((group, index) => (index === 0 ? group : [{ kind: 'separator', id: `separator-${String(index)}` }, ...group]))
}

/**
 * The menu of a right click on text, in Floti's window and in each panel's:
 * the spelling of the word under it, then Cut, Copy, Paste and Select all.
 * Main says what applies (`main/textMenu.ts`) and does what is chosen; where
 * the click was, and on what, the page itself knows.
 */
export function TextMenu(): JSX.Element | null {
  const [open, setOpen] = useState<Open | null>(null)

  useEffect(() => {
    let clicked: MouseEvent | null = null
    const stop = eachWindow((view) => {
      const onClick = (event: MouseEvent): void => {
        clicked = event
      }
      view.addEventListener('contextmenu', onClick, true)
      return () => view.removeEventListener('contextmenu', onClick, true)
    })
    const off = desktop.on('textMenu:asked', (ask) => {
      const click = clicked
      clicked = null
      if (click === null || !isElement(click.target)) return
      const view = windowOf(click.target)
      if (panelWindowName(view) !== ask.window) return
      // A terminal's right click is its own: what it puts under the pointer is a field only to Chromium.
      if (click.target.closest('.xterm') !== null) return
      if (rowsOf(ask).length > 0) setOpen({ ask, view, at: { x: click.clientX, y: click.clientY } })
    })
    return () => {
      off()
      stop()
    }
  }, [])

  if (open === null) return null
  const { ask, view, at } = open
  return (
    <InWindow value={view}>
      <Menu
        label="Text"
        entries={rowsOf(ask)}
        at={at}
        ofField
        onSelect={(id) => desktop.send('textMenu:act', { ...(ask.window === undefined ? {} : { window: ask.window }), act: JSON.parse(id) as TextMenuAct })}
        onDismiss={() => setOpen(null)}
      />
    </InWindow>
  )
}
