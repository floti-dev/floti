import { expect, it, vi } from 'vitest'
import { arrangementOf, floatPanel, keepPanel, openPanel, paneId, sessionRef, type Arrangement, type PanelRef } from '@floti/core/types'
import type { PanelSubject } from '@floti/ui'
import { allOut, panelViews, tabToward, type DrawnAt } from './panelViews'

const FILE: PanelRef = { kind: 'file', root: '/work', path: '/work/a.ts' }
const maker = sessionRef(1)
const beside = openPanel(arrangementOf(maker), FILE, { maker })
const apart = floatPanel(beside, paneId(FILE))
const file = { id: paneId(FILE), ref: FILE, window: null, key: 'session:1' }

const named = (ref: PanelRef): PanelSubject => ({ name: paneId(ref), icon: { kind: 'file' }, owner: null, facts: [] })

function drawn(onShow: Arrangement | null, inFront: string | null = null) {
  const at = new Map<string, DrawnAt>()
  const commitAt = vi.fn()
  const commit = vi.fn()
  panelViews({
    onShow,
    out: [file],
    inFront,
    arrangementAt: () => apart,
    commit,
    commitAt,
    viewOf: (ref, each) => {
      at.set(paneId(ref), each)
      return null
    },
    trailOf: () => undefined,
    subjectOf: () => undefined,
    onShowTab: vi.fn(),
    onCloseTab: vi.fn()
  })
  return { at, commit, commitAt }
}

it('draws a panel that is out from its own arrangement, whatever is on show', () => {
  for (const onShow of [null, arrangementOf(sessionRef(2)), apart]) {
    const { at, commit, commitAt } = drawn(onShow)
    const its = at.get(paneId(FILE))!
    expect(its).toMatchObject({ arrangement: apart, maker, isOut: true, alone: true, focused: false })
    its.commit((now) => now)
    expect(commitAt).toHaveBeenCalledExactlyOnceWith('session:1', expect.any(Function))
    expect(commit).not.toHaveBeenCalled()
  }
  expect(drawn(null, paneId(FILE)).at.get(paneId(FILE))?.focused).toBe(true)
})

it('draws it once where another arrangement on show has it as well', () => {
  const { at } = drawn(openPanel(arrangementOf(sessionRef(2)), FILE, { maker: sessionRef(2) }))
  expect([...at].map(([id, { isOut }]) => [id, isOut])).toEqual([[paneId(FILE), true], ['session:2', false]])
})

it('has the tabs of a panel in the view of the one in front, and none for one alone', () => {
  const NOTE: PanelRef = { kind: 'file', root: '/work', path: '/work/b.ts' }
  const two = openPanel(keepPanel(beside, paneId(FILE)), NOTE, { maker })
  const onShowTab = vi.fn()
  const none = vi.fn()
  const views = panelViews({
    onShow: two,
    out: [],
    inFront: null,
    arrangementAt: () => two,
    commit: none,
    commitAt: none,
    viewOf: (ref) => ({ subject: named(ref), body: null }),
    trailOf: () => undefined,
    subjectOf: named,
    onShowTab,
    onCloseTab: none
  })
  expect([...views.keys()]).toEqual(['session:1', paneId(NOTE)])
  expect(views.get('session:1')?.tabs).toBeUndefined()
  const row = views.get(paneId(NOTE))!.tabs!
  expect(row.tabs.map(({ id, replacedNext }) => [id, replacedNext])).toEqual([[paneId(FILE), false], [paneId(NOTE), true]])
  expect([tabToward(row, 1), tabToward(row, -1)]).toEqual([paneId(FILE), paneId(FILE)])
  row.onShow(paneId(FILE), false)
  expect(onShowTab).toHaveBeenCalledExactlyOnceWith(FILE, expect.objectContaining({ arrangement: two }), false)
})

it('has nothing to draw where every panel is out', () => {
  expect(allOut(apart)).toEqual([])
  expect(allOut(floatPanel(arrangementOf(maker), 'session:1'))).toEqual([maker])
})
