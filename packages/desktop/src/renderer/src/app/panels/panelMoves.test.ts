import { expect, it } from 'vitest'
import { arrangementOf, floatPanel, focusPanel, openPanel, paneId, sessionRef, type PanelRef } from '@floti/core/types'
import { panelAfter } from './panelMoves'

const file = (path: string): PanelRef => ({ kind: 'file', root: '/work', path })

it('goes round the panels in reading order, past the one in a window of its own', () => {
  const [a, b] = [file('/work/a.ts'), file('/work/b.ts')]
  const three = openPanel(openPanel(arrangementOf(sessionRef(1)), a, { keep: true }), b, { keep: true })
  const now = focusPanel(floatPanel(three, paneId(a)), 'session:1')
  expect(panelAfter(now, 1)).toBe(paneId(b))
  expect(panelAfter(focusPanel(now, paneId(b)), 1)).toBe('session:1')
  expect(panelAfter(arrangementOf(sessionRef(1)), 1)).toBeNull()
})
