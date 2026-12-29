import { describe, expect, it } from 'vitest'
import {
  arrangementOf,
  closePanel,
  EMPTY_ARRANGEMENT,
  floatPanel,
  keepPanel,
  focusedPanel,
  hasPanel,
  marksOf,
  openPanel,
  paneId,
  panelsOf,
  sessionRef,
  setAside,
  tabsOf,
  type Arrangement,
  type PanelRef
} from '@floti/core/types'
import {
  arrangementOnShow,
  besideSession,
  changeAt,
  changeHeld,
  changeOnShow,
  closeEverywhere,
  closePage,
  groupKey,
  heldPanels,
  hold,
  isOnShowFor,
  KEPT_LIVE,
  livePanels,
  looseKey,
  NO_ARRANGEMENTS,
  openFor,
  openFromPage,
  openHere,
  openPage,
  panelIsOut,
  panelsOut,
  sessionsReplaced,
  settledWindow,
  showChild,
  showGroup,
  showHolding,
  showPanelOf,
  showSession,
  takenUp,
  type Arrangements
} from './arrangements'
import { groupMade } from './groups/together'

const file = (path: string): PanelRef => ({ kind: 'file', root: '/work', path })
const HERE = { host: 'local' }
const idsOf = (arrangement: Arrangement | undefined): string[] => panelsOf(arrangement ?? EMPTY_ARRANGEMENT).map(paneId)
const focusOf = (window: Arrangements): string | null => {
  const ref = focusedPanel(arrangementOnShow(window))
  return ref === null ? null : paneId(ref)
}
const numbers = ({ all }: Arrangements): number[] =>
  [...all.values()].flatMap(({ arrangement }) => arrangement.tiled.places.map((place) => place.id))

/** Sessions 1 and 2, each shown with a file beside it, 2 on show. */
const two = openHere(
  showSession(openHere(showSession(NO_ARRANGEMENTS, sessionRef(1)), file('/work/a.ts'), HERE), sessionRef(2)),
  file('/work/b.ts'),
  HERE
)

describe('the arrangements a window holds', () => {
  it('show each session as it was left, numbered apart', () => {
    expect(idsOf(arrangementOnShow(two))).toEqual(['session:2', paneId(file('/work/b.ts'))])
    const back = showSession(two, sessionRef(1))
    expect(idsOf(arrangementOnShow(back))).toEqual(['session:1', paneId(file('/work/a.ts'))])
    expect(back.recent).toEqual(['session:1', 'session:2'])
    expect(new Set(numbers(back)).size).toBe(4)
  })

  it('focus a session that is on show already, and close the page over it', () => {
    const child = openPage(showChild(two, sessionRef(3), sessionRef(2)), { kind: 'settings' })
    const again = showSession(child, sessionRef(3))
    expect([again.shown, focusOf(again), again.page]).toEqual(['session:2', 'session:3', null])
    expect(idsOf(arrangementOnShow(again))).toHaveLength(3)
  })

  it('bring a session back in the group on show it was minimized in, as itself or as a child', () => {
    const members = [1, 2].reduce((all, id) => openPanel(all, sessionRef(id)), EMPTY_ARRANGEMENT)
    const group = showGroup(two, 'local', 'g', setAside(members, 'session:1'), (same) => same)
    const child = showChild(group, sessionRef(1), sessionRef(9))
    for (const back of [showSession(group, sessionRef(1)), child]) {
      expect([back.shown, focusOf(back), arrangementOnShow(back).aside]).toEqual([groupKey('local', 'g'), 'session:1', []])
    }
  })

  it('show a child beside its parent, on show or not', () => {
    const child = showChild(two, sessionRef(3), sessionRef(1))
    expect([child.shown, focusOf(child)]).toEqual(['session:1', 'session:3'])
    expect(marksOf(arrangementOnShow(child), 'session:3').maker).toEqual(sessionRef(1))
  })

  it('open a panel beside the session in focus, or in one of no session when nothing is on show', () => {
    expect(marksOf(arrangementOnShow(two), paneId(file('/work/b.ts'))).maker).toEqual(sessionRef(2))
    const loose = openHere(NO_ARRANGEMENTS, file('/work/a.ts'), { host: 'build-box' })
    expect(loose.shown).toBe(looseKey('build-box'))
    expect(idsOf(arrangementOnShow(loose))).toEqual([paneId(file('/work/a.ts'))])
  })

  it('open one that does not take the keyboard under the page someone is on', () => {
    const page = openPage(two, { kind: 'settings' })
    expect(openHere(page, file('/work/c.ts'), { ...HERE, focus: false }).page).toEqual({ kind: 'settings' })
    expect(openHere(page, file('/work/c.ts'), HERE).page).toBeNull()
  })

  it('open one for the session that asked, wherever that is, and leave what is on show', () => {
    const there = openFor(two, { kind: 'artifact', artifact: 'ab' }, [sessionRef(1)])
    expect(there.shown).toBe('session:2')
    expect(idsOf(there.all.get('session:1')?.arrangement)).toContain('artifact:ab')
    expect(focusedPanel(there.all.get('session:1')!.arrangement)).not.toEqual({ kind: 'artifact', artifact: 'ab' })
  })

  it("open a plugin's page for a session in the plugin's own panel, and not where the session reads", () => {
    const page = (tab: string): PanelRef => ({ kind: 'plugin', plugin: 'notes', tab, params: {}, title: null })
    const read = paneId(file('/work/b.ts'))
    const readWith = (strip: boolean) => {
      const window = ['one', 'two'].reduce((now, tab) => openFor(now, page(tab), [sessionRef(2)], undefined, undefined, strip), two)
      const { arrangement } = window.all.get('session:2')!
      expect(idsOf(arrangement)).toContain(paneId(page('two')))
      return tabsOf(arrangement, read).map(paneId)
    }
    expect(readWith(true)).toEqual([read])
    expect(readWith(false)).toEqual([read, paneId(page('two'))])
  })

  it('say whether what a session opens is seen at once: not from another arrangement, nor under a page', () => {
    expect(isOnShowFor(two, [sessionRef(2)])).toBe(true)
    expect(isOnShowFor(two, [sessionRef(9), sessionRef(2)])).toBe(true)
    expect(isOnShowFor(two, [sessionRef(1), sessionRef(2)])).toBe(false)
    expect(isOnShowFor(two, [sessionRef(9)])).toBe(false)
    expect(isOnShowFor(openPage(two, { kind: 'settings' }), [sessionRef(2)])).toBe(false)
  })

  it('open one for a session nobody has shown beside the one that started it, held behind the others', () => {
    const there = openFor(two, file('/work/c.ts'), [sessionRef(9), sessionRef(8)])
    expect(there.recent).toEqual(['session:2', 'session:1', 'session:8'])
    const { arrangement } = there.all.get('session:8')!
    expect(marksOf(arrangement, paneId(file('/work/c.ts'))).maker).toEqual(sessionRef(9))
    expect(new Set(numbers(there)).size).toBe(numbers(there).length)
  })

  it('come back by a panel one of them holds, and stay as they are for one none does', () => {
    const back = showHolding(two, paneId(file('/work/a.ts')))
    expect([back.shown, focusOf(back)]).toEqual(['session:1', paneId(file('/work/a.ts'))])
    expect(showHolding(two, 'session:99')).toBe(two)
  })

  it('change apart, or all at once', () => {
    const one = changeOnShow(two, (now) => closePanel(now, paneId(file('/work/b.ts'))))
    expect(heldPanels(one).map(paneId)).toEqual(['session:1', paneId(file('/work/a.ts')), 'session:2'])
    expect(changeHeld(two, (now) => now)).toBe(two)
    const shared = openHere(two, file('/work/a.ts'), HERE)
    const gone = closeEverywhere(shared, paneId(file('/work/a.ts')))
    expect([...gone.all.values()].some(({ arrangement }) => hasPanel(arrangement, paneId(file('/work/a.ts'))))).toBe(false)
  })

  it('keep the terminals of the one on show and the eight used last', () => {
    let window = NO_ARRANGEMENTS
    for (let id = 1; id <= 20; id++) window = showSession(window, sessionRef(id))
    const kept = Array.from({ length: KEPT_LIVE + 1 }, (_, at) => `session:${String(20 - at)}`)
    expect(livePanels(window).map(paneId)).toEqual(kept)
    expect(heldPanels(window)).toHaveLength(20)
  })
})

describe('what is open beside a session', () => {
  const [a, b, c] = [file('/work/a.ts'), file('/work/b.ts'), file('/work/c.ts')]
  const every = (): boolean => true
  const own = floatPanel(
    [a, b, c].reduce((all, ref) => openPanel(all, ref, { maker: sessionRef(1), keep: true }), arrangementOf(sessionRef(1))),
    paneId(b)
  )

  it('is every panel of its own arrangement but the session, wherever it stands, that is still there', () => {
    const all = setAside(own, paneId(c))
    expect(besideSession(all, sessionRef(1), every).map(paneId).sort()).toEqual([a, b, c].map(paneId))
    const gone = (ref: PanelRef): boolean => paneId(ref) !== paneId(a)
    expect(besideSession(all, sessionRef(1), gone)).toHaveLength(2)
    expect(besideSession(all, sessionRef(1), gone, every)).toHaveLength(3)
  })

  it('does not count the session under the number it had before a restart', () => {
    const isNow = (ref: PanelRef): boolean => paneId(ref) !== 'session:1'
    expect(besideSession(arrangementOf(sessionRef(1)), sessionRef(7), isNow, every)).toEqual([])
  })

  it('comes in front in the session’s own arrangement, though a group on show has the session', () => {
    const grouped = showGroup(NO_ARRANGEMENTS, 'local', 'g1', arrangementOf(sessionRef(1)), (same) => same)
    const shown = showPanelOf(grouped, sessionRef(1), paneId(a), own)
    expect([shown.shown, focusOf(shown)]).toEqual(['session:1', paneId(a)])
    // One set aside has a place again.
    const aside = showPanelOf(grouped, sessionRef(1), paneId(c), setAside(own, paneId(c)))
    expect(focusOf(aside)).toBe(paneId(c))
  })
})

describe('a session in the place of another', () => {
  it('has its arrangement, and its place in the others', () => {
    const next = sessionsReplaced(showChild(two, sessionRef(3), sessionRef(2)), new Map([[2, 20], [3, 30]]), 'local')
    expect([next.shown, next.recent]).toEqual(['session:20', ['session:20', 'session:1']])
    expect(idsOf(arrangementOnShow(next))).toEqual(expect.arrayContaining(['session:20', 'session:30']))
    expect(marksOf(arrangementOnShow(next), 'session:30').maker).toEqual(sessionRef(20))
  })

  it('takes up what was kept for it under the number it had before a restart', () => {
    const kept = arrangementOnShow(two)
    const taken = takenUp(kept, sessionRef(7), () => false)
    expect(idsOf(taken)).toEqual(['session:7', paneId(file('/work/b.ts'))])
    expect(takenUp(kept, sessionRef(2), () => true)).toBe(kept)
    // The other one is still there, so this is no return of it.
    expect(takenUp(kept, sessionRef(7), () => true)).toBe(kept)
  })
})

describe('the window as it can be drawn', () => {
  it('has the one used last before in place of one with nothing left', () => {
    const left = settledWindow(two, (ref) => ref.kind === 'session' && ref.id === 1)
    expect([left.shown, left.recent]).toEqual(['session:1', ['session:1']])
    expect(idsOf(arrangementOnShow(left))).toEqual(['session:1'])
  })

  it('keeps what else is on show with a session that is gone, until another is shown', () => {
    const without = (ref: { kind: string; id?: unknown }): boolean => !(ref.kind === 'session' && ref.id === 2)
    const left = settledWindow(two, without)
    expect(idsOf(arrangementOnShow(left))).toEqual([paneId(file('/work/b.ts'))])
    expect(settledWindow(showSession(left, sessionRef(1)), without).all.has('session:2')).toBe(false)
  })

  it('is the same window when nothing is gone, and closes a page whose thing is', () => {
    expect(settledWindow(two, () => true)).toBe(two)
    const page = openPage(two, { kind: 'project', path: '/gone' })
    expect(settledWindow(page, (ref) => ref.kind !== 'project').page).toBeNull()
    expect(closePage(two)).toBe(two)
  })
})

describe('a web page another page opened', () => {
  const page = (id: number): PanelRef => ({ kind: 'browser', page: id })
  const one = openHere(showSession(NO_ARRANGEMENTS, sessionRef(1)), page(1), HERE)

  it('stands beside it, with its owner, and takes the focus from it only when asked to', () => {
    const quiet = openFromPage(one, page(2), 'browser:1', false)
    expect(idsOf(arrangementOnShow(quiet))).toEqual(['session:1', 'browser:1', 'browser:2'])
    expect(focusOf(quiet)).toBe('browser:1')
    expect(marksOf(arrangementOnShow(quiet), 'browser:2').maker).toEqual(marksOf(arrangementOnShow(one), 'browser:1').maker)
    expect(focusOf(openFromPage(one, page(2), 'browser:1', true))).toBe('browser:2')
  })

  it('goes where that one is, though another session is on show', () => {
    const away = openFromPage(showSession(one, sessionRef(2)), page(2), 'browser:1', true)
    expect(away.shown).toBe('session:2')
    expect(idsOf(away.all.get('session:1')?.arrangement)).toContain('browser:2')
    expect(openFromPage(one, page(2), 'browser:9', true)).toBe(one)
  })
})

describe('a group', () => {
  const same = (arrangement: Arrangement): Arrangement => arrangement
  const beside = changeOnShow(two, (now) => openPanel(openPanel(now, sessionRef(3)), file('/work/c.ts'), { maker: sessionRef(3) }))
  const made = groupMade(beside, 'session:2', 'g1', { parentOf: () => null, leftOf: () => undefined })

  it('is made of what is on show, and leaves the session its arrangement as it was', () => {
    expect(made.shown).toBe(groupKey('local', 'g1'))
    expect(idsOf(arrangementOnShow(made))).toEqual(idsOf(arrangementOnShow(beside)))
    expect(idsOf(made.all.get('session:2')?.arrangement).sort()).toEqual(idsOf(arrangementOnShow(two)).sort())
    expect(new Set(numbers(made)).size).toBe(numbers(made).length)
  })

  it('is come back to as it was left', () => {
    const elsewhere = showSession(made, sessionRef(1))
    expect(elsewhere.shown).toBe('session:1')
    const back = showGroup(elsewhere, 'local', 'g1', EMPTY_ARRANGEMENT, same)
    expect(arrangementOnShow(back).tiled.root).toEqual(arrangementOnShow(made).tiled.root)
  })

  it('has a session that another group has too, and shows it where it is', () => {
    const other = showGroup(made, 'local', 'g2', openPanel(EMPTY_ARRANGEMENT, sessionRef(3)), same)
    expect(focusOf(showSession(other, sessionRef(3)))).toBe('session:3')
    expect(heldPanels(other).filter((ref) => paneId(ref) === 'session:3')).toHaveLength(1)
  })

  it('stays with no panels, and goes with its group', () => {
    const empty = changeOnShow(made, () => EMPTY_ARRANGEMENT)
    expect(settledWindow(empty, () => true).shown).toBe(groupKey('local', 'g1'))
    const removed = settledWindow(made, () => true, () => false)
    expect(removed.shown).toBe('session:2')
    expect(removed.all.has('session:1')).toBe(true)
  })
})

describe('a panel in a window of its own', () => {
  const A = file('/work/a.ts')
  /** Session 1's file is out, and then session 1 too; 2 is on show. */
  const fileOut = changeAt(two, 'session:1', (now) => floatPanel(now, paneId(A)))
  const bothOut = changeAt(fileOut, 'session:1', (now) => floatPanel(now, 'session:1'))

  it('is out once, whatever is on show, and stays live', () => {
    const twice = changeAt(openHere(fileOut, A, HERE), 'session:2', (now) => floatPanel(openPanel(now, A, {}), paneId(A)))
    expect(panelsOut(twice).map(({ id, key }) => [id, key])).toEqual([[paneId(A), 'session:2']])
    const many = Array.from({ length: KEPT_LIVE + 2 }, (_, at) => at + 10).reduce((window, id) => showSession(window, sessionRef(id)), fileOut)
    expect(livePanels(many).map(paneId)).toContain(paneId(A))
  })

  it('is not brought here by a click where nothing else of its arrangement is', () => {
    expect(showSession(bothOut, sessionRef(1))).toBe(bothOut)
    expect(showHolding(bothOut, paneId(A))).toBe(bothOut)
    expect(showSession(fileOut, sessionRef(1)).shown).toBe('session:1')
  })

  it('stays in it when it is opened again', () => {
    expect(openHere(fileOut, A, HERE)).toBe(fileOut)
    expect(openFor(fileOut, A, [sessionRef(1)])).toBe(fileOut)
    expect(showChild(bothOut, sessionRef(1), sessionRef(2))).toBe(bothOut)
  })

  it('takes what is opened in it as a tab, and shows the one asked for there', () => {
    const kept = changeAt(fileOut, 'session:1', (now) => keepPanel(now, paneId(A)))
    const strip = { ...HERE, strip: true }
    const page = (tab: string): PanelRef => ({ kind: 'plugin', plugin: 'notes', tab, params: {}, title: null })
    const own = openHere(kept, page('one'), { ...strip, keep: true })
    const away = changeAt(own, own.shown!, (now) => floatPanel(now, paneId(page('one'))))
    const both = openHere(away, page('two'), strip)
    expect(panelsOut(both).map(({ id }) => id)).toContain(paneId(page('two')))
    expect(panelsOut(openHere(both, page('one'), strip)).map(({ id }) => id)).toContain(paneId(page('one')))
    // Held where it is, and not brought in front of what somebody reads there.
    expect(openHere(both, page('one'), { ...strip, focus: false })).toBe(both)
    expect(panelIsOut(both, paneId(page('one')))).toBe(true)
  })

  it('has a child, and what is opened from it, in its arrangement here', () => {
    const child = showChild(bothOut, sessionRef(3), sessionRef(1))
    expect([child.shown, focusOf(child)]).toEqual(['session:1', 'session:3'])
    expect(panelsOut(child)).toHaveLength(2)
    const from = panelsOut(bothOut).find(({ id }) => id === 'session:1')!
    const opened = openHere(bothOut, file('/work/c.ts'), { ...HERE, from })
    expect(opened.shown).toBe('session:1')
    expect(marksOf(arrangementOnShow(opened), paneId(file('/work/c.ts'))).maker).toEqual(sessionRef(1))
  })

  it('of the last run is held behind what is on show, and not over what is held already', () => {
    const { arrangement } = fileOut.all.get('session:1')!
    const held = hold(showSession(NO_ARRANGEMENTS, sessionRef(2)), 'session:1', { session: sessionRef(1), host: 'local', arrangement })
    expect([held.shown, held.recent]).toEqual(['session:2', ['session:2', 'session:1']])
    expect(panelsOut(held)).toHaveLength(1)
    expect(new Set(numbers(held)).size).toBe(numbers(held).length)
    expect(hold(held, 'session:2', { session: sessionRef(2), host: 'local', arrangement })).toBe(held)
  })
})
