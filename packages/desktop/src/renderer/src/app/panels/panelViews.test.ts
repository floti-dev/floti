import { expect, it, vi } from 'vitest'
import { arrangementOf, floatPanel, openPanel, paneId, sessionRef, type Arrangement, type PanelRef } from '@floti/core/types'
import { allOut, panelViews, type DrawnAt } from './panelViews'

const FILE: PanelRef = { kind: 'file', root: '/work', path: '/work/a.ts' }
const maker = sessionRef(1)
const beside = openPanel(arrangementOf(maker), FILE, { maker })
const apart = floatPanel(beside, paneId(FILE))
const file = { id: paneId(FILE), ref: FILE, window: null, key: 'session:1' }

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
    trailOf: () => undefined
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

it('has nothing to draw where every panel is out', () => {
  expect(allOut(apart)).toEqual([])
  expect(allOut(floatPanel(arrangementOf(maker), 'session:1'))).toEqual([maker])
})
