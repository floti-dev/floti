import { describe, expect, it } from 'vitest'
import { EMPTY_LAYOUT, openTab, paneId, toSaved, type PaneLayout, type PaneRef } from '@floti/core/types'
import { arrangementOnShow, changeHeld, holdArrangement, windowOnly } from './arrangements'
import { restoredInPlace } from './restoredPanes'

const session = (id: number): PaneRef => ({ kind: 'session', id })
const layoutOf = (...refs: PaneRef[]): PaneLayout => refs.reduce((layout, ref) => openTab(layout, ref), EMPTY_LAYOUT)
const tabsOf = (layout: PaneLayout): string[] => layout.groups.flatMap((group) => group.tabs.map(paneId))
const project: PaneRef = { kind: 'project', path: '/work/alpha' }

describe('sessions a crash took, restored', () => {
  it('go back to the tab they have, the place the saved layout had them, or a tab of their own', () => {
    const saved = toSaved(layoutOf(session(2), project))
    const now = windowOnly(layoutOf(session(1), project, { kind: 'restore' }))
    const pairs = new Map([
      [1, 11],
      [2, 12],
      [3, 13]
    ])
    expect(tabsOf(arrangementOnShow(changeHeld(now, restoredInPlace(saved, pairs))))).toEqual([
      'session:12',
      'session:11',
      paneId(project),
      'session:13'
    ])
  })

  it('go back into an arrangement that is not on show, and are not opened in the one that is', () => {
    const now = holdArrangement(windowOnly(layoutOf(session(1))), 'other', layoutOf(session(2)))
    const after = changeHeld(now, restoredInPlace(null, new Map([[2, 12]])))
    expect([...after.all.values()].map(tabsOf)).toEqual([['session:1'], ['session:12']])
  })
})
