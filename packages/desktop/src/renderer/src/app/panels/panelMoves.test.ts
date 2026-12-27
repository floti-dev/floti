import { expect, it } from 'vitest'
import { arrangementOf, floatPanel, focusPanel, openPanel, paneId, sessionRef, type PanelRef } from '@floti/core/types'
import { panelAfter } from './panelMoves'

const file = (path: string): PanelRef => ({ kind: 'file', root: '/work', path })

it('goes round every panel, the floating ones last and in one order whichever is on top', () => {
  const [a, b] = [file('/work/a.ts'), file('/work/b.ts')]
  let now = openPanel(openPanel(arrangementOf(sessionRef(1)), a, { keep: true }), b, { keep: true })
  now = floatPanel(floatPanel(now, paneId(a)), paneId(b))
  now = focusPanel(now, 'session:1')
  const seen: string[] = []
  for (let step = 0; step < 3; step++) {
    now = focusPanel(now, panelAfter(now, 1)!)
    seen.push(paneId([...now.floating.map(({ ref }) => ref)].find((ref) => paneId(ref) === now.floatFocused) ?? sessionRef(1)))
  }
  expect(seen).toEqual([paneId(a), paneId(b), 'session:1'])
  expect(panelAfter(arrangementOf(sessionRef(1)), 1)).toBeNull()
})
