import { expect, it } from 'vitest'
import { arrangementOf, focusPanel, paneId, placePanel, sessionRef, setAside, tiledPanels, type Arrangement, type PanelRef } from '@floti/core/types'
import { fitted } from './panelRoom'

const OWN = sessionRef(1)
const [A, B] = ['a', 'b'].map((name): PanelRef => ({ kind: 'file', root: '/work', path: `/work/${name}` })) as [PanelRef, PanelRef]
const standing = (arrangement: Arrangement): string[] => tiledPanels(arrangement).map(paneId)

it('counts the strip in the room as soon as a panel is in it', () => {
  // Two high over the strip take 140 + 1 + 140 + 1 + 32.
  const stack = placePanel(arrangementOf(OWN), A, null, 'bottom')
  const minimized = setAside(placePanel(stack, B, null, 'right'), paneId(B))
  const at = (height: number, arrangement: Arrangement): string[] => standing(fitted(arrangement, arrangement, { width: 1000, height, gap: 1 }, OWN))
  expect(at(281, stack)).toHaveLength(2)
  expect(at(314, minimized)).toHaveLength(2)
  expect(at(313, focusPanel(minimized, paneId(OWN)))).toEqual([paneId(OWN)])
})

it('gives a panel from the strip its own place, though another has to make room', () => {
  const row = placePanel(placePanel(arrangementOf(OWN), A, null, 'right'), B, null, 'right')
  const room = { width: 420, height: 400, gap: 1 }
  const two = setAside(row, paneId(B))
  const back = fitted(focusPanel(two, paneId(B)), two, room, OWN)
  expect(standing(back)).toEqual([OWN, B].map(paneId))
  // B stood on the right of A, and does again.
  expect(standing(fitted(focusPanel(back, paneId(A)), back, room, OWN))).toEqual([OWN, A].map(paneId))
})
