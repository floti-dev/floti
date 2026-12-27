import { describe, expect, it } from 'vitest'
import { closeTab, EMPTY_LAYOUT, openTab, paneId, splitWith, type PaneLayout, type PaneRef } from '@floti/core/types'
import {
  arrangementOnShow,
  changeHeld,
  changeOnShow,
  holdArrangement,
  reconcileArrangements,
  showArrangement,
  WINDOW_ARRANGEMENT,
  windowOnly,
  type Arrangements
} from './arrangements'

const session = (id: number): PaneRef => ({ kind: 'session', id })
const BROWSER: PaneRef = { kind: 'browser' }
/** Two panes side by side, a tab in each. */
const pair = (left: PaneRef, right: PaneRef): PaneLayout =>
  splitWith(openTab(openTab(EMPTY_LAYOUT, left), right), paneId(right), 1, 'right')

const groupIds = ({ all }: Arrangements): number[] => [...all.values()].flatMap((layout) => layout.groups.map((group) => group.id))
const tabsOf = (layout: PaneLayout | undefined): string[] => layout?.groups.flatMap((group) => group.tabs.map(paneId)) ?? []

const two = holdArrangement(windowOnly(pair(session(1), session(2))), 'other', pair(session(3), session(4)))

describe('the arrangements a window holds', () => {
  it('number their groups apart, the tree, the focus and the tabs going with them', () => {
    expect(new Set(groupIds(two)).size).toBe(4)
    const other = two.all.get('other')!
    expect(other.root).toMatchObject({ children: other.groups.map((group) => ({ group: group.id })) })
    expect(other.focused).toBe(other.groups[1]!.id)
    expect(tabsOf(other)).toEqual(['session:3', 'session:4'])
  })

  it('stay numbered apart as panes open in one and then in another', () => {
    const splits = (at: Arrangements): Arrangements =>
      changeOnShow(at, (layout) => {
        const target = layout.groups[0]!
        const opened = openTab(layout, session(layout.nextId + 100), target.id)
        return splitWith(opened, `session:${String(layout.nextId + 100)}`, target.id, 'bottom')
      })
    const after = splits(showArrangement(splits(two), 'other'))
    expect(groupIds(after)).toHaveLength(6)
    expect(new Set(groupIds(after)).size).toBe(6)
  })

  it('never use an id again for an arrangement put in another’s place', () => {
    const again = holdArrangement(two, 'other', pair(session(5), session(6)))
    const before = groupIds(two)
    expect(again.all.get('other')!.groups.some((group) => before.includes(group.id))).toBe(false)
  })

  it('swap which is on show, and keep the one on show for a key that is not held', () => {
    expect(arrangementOnShow(two)).toBe(two.all.get(WINDOW_ARRANGEMENT))
    expect(arrangementOnShow(showArrangement(two, 'other'))).toBe(two.all.get('other'))
    expect(showArrangement(two, 'gone')).toBe(two)
  })

  it('change apart, or all of them, each told whether it is on show and what the others are', () => {
    const one = changeOnShow(two, (layout) => closeTab(layout, 'session:1'))
    expect([...one.all.values()].map(tabsOf)).toEqual([['session:2'], ['session:3', 'session:4']])

    const seen: Array<[boolean, string[][]]> = []
    changeHeld(two, (layout, { onShow, others }) => {
      seen.push([onShow, others.map(tabsOf)])
      return layout
    })
    expect(seen).toEqual([
      [true, [['session:3', 'session:4']]],
      [false, [['session:1', 'session:2']]]
    ])
  })

  it('drop what is gone from each, and give what has no tab one in the arrangement on show', () => {
    const drawn = reconcileArrangements(two, (ref) => ref.kind !== 'session' || ref.id !== 4, [BROWSER])
    expect([...drawn.all.values()].map(tabsOf)).toEqual([['session:1', 'session:2', 'browser'], ['session:3']])
    // One that another arrangement holds has its tab.
    const back = reconcileArrangements(showArrangement(drawn, 'other'), () => true, [BROWSER])
    expect(tabsOf(back.all.get('other'))).toEqual(['session:3'])
  })
})
