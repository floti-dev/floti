import { describe, expect, it } from 'vitest'
import { paneId, sessionRef, type SessionRef } from '../panes'
import { placeRects } from '../tree'
import { pluginPageId } from '../../plugins/tabs'
import {
  arrangementOf,
  bringTab,
  closePanel,
  dockPanel,
  drawnPanels,
  dropGone,
  EMPTY_ARRANGEMENT,
  floatPanel,
  focusedPanel,
  focusPanel,
  focusStays,
  forgetWebPages,
  frontOf,
  joinPanel,
  keepPanel,
  marksOf,
  openPanel,
  panelsOf,
  panelToward,
  tiledPlace,
  placePanel,
  placeTab,
  refreshPanels,
  renameOwner,
  renumbered,
  replaceSessions,
  resizePanels,
  setAside,
  setOthersAside,
  standingPanels,
  tabsOf,
  TABS_MAX,
  sessionInFocus,
  settleListed,
  withOwnPanel,
  toSavedArrangement,
  fromSavedArrangement,
  goBack,
  goForward,
  nextOnTrail,
  trailLengths,
  TRAIL_MAX,
  zoomPanel,
  type Arrangement,
  type ListedPanel,
  type PanelRef,
  type SavedArrangement
} from '.'

const CHAT = sessionRef(1)
const CHILD = sessionRef(2)
const OTHER = sessionRef(3)
const file = (name: string): PanelRef => ({ kind: 'file', root: 'C:\\my work', path: `C:\\my work\\${name}` })
const A = file('a.ts')
const B = file('b.ts')
const C = file('c.ts')
const TERMINAL: PanelRef = { kind: 'terminal', id: 5, path: 'C:\\my work', pterm: 9, startedAtMs: 100 }
const quiet = (maker: SessionRef = CHAT) => ({ maker, focus: false })

const ids = (arrangement: Arrangement): string[] => panelsOf(arrangement).map(paneId)
const focus = (arrangement: Arrangement): string | null => {
  const ref = focusedPanel(arrangement)
  return ref === null ? null : paneId(ref)
}
/** Where a tiled panel stands, in hundredths: x, y, width, height. */
const at = (arrangement: Arrangement, ref: PanelRef): number[] | null => {
  const place = tiledPlace(arrangement.tiled, paneId(ref))
  if (place === undefined) return null
  const { x, y, width, height } = placeRects(arrangement.tiled.root).get(place.id)!
  return [x, y, width, height].map((part) => Math.round(part * 100))
}

describe('a panel set aside', () => {
  const three = openPanel(openPanel(arrangementOf(CHAT), CHILD, quiet()), TERMINAL, quiet())
  const without = setAside(three, paneId(CHILD))
  const standing = (arrangement: Arrangement): string[] => standingPanels(arrangement).map(paneId)

  it('is held without a place, and gets its own again when it is opened or focused', () => {
    expect(standing(without)).toEqual([CHAT, TERMINAL].map(paneId))
    expect(ids(without)).toEqual([CHAT, TERMINAL, CHILD].map(paneId))
    expect(openPanel(without, CHILD, quiet())).toBe(without)
    const back = openPanel(without, CHILD, { maker: CHAT })
    expect(standing(back)).toEqual([CHAT, CHILD, TERMINAL].map(paneId))
    expect(focus(back)).toBe(paneId(CHILD))
    expect(focus(focusPanel(without, paneId(CHILD)))).toBe(paneId(CHILD))
  })

  it('leaves its place to the one named', () => {
    const more = openPanel(three, A, quiet())
    const instead = setAside(more, paneId(CHILD), paneId(A))
    expect(standing(instead)).toEqual([CHAT, A, TERMINAL].map(paneId))
    expect(at(instead, A)).toEqual(at(three, CHILD))
  })

  it('leaves the keyboard where it was, or to the one that takes its place', () => {
    const more = openPanel(three, A, { maker: CHAT })
    expect(focus(setAside(more, paneId(CHILD), paneId(A)))).toBe(paneId(A))
    expect(focus(setAside(more, paneId(CHILD)))).toBe(paneId(A))
    const onChild = focusPanel(more, paneId(CHILD))
    expect(focus(setAside(onChild, paneId(CHILD), paneId(A)))).toBe(paneId(A))
    expect(focus(setAside(onChild, paneId(TERMINAL), paneId(A)))).toBe(paneId(CHILD))
  })

  it('goes when it is closed or gone, is placed by hand, and follows its session', () => {
    expect(ids(closePanel(without, paneId(CHILD)))).toEqual([CHAT, TERMINAL].map(paneId))
    expect(standing(placePanel(without, CHILD, null, 'left'))[0]).toBe(paneId(CHILD))
    expect(replaceSessions(without, new Map([[CHILD.id, 9]])).aside).toEqual([sessionRef(9)])
    expect(standing([CHAT, TERMINAL].map(paneId).reduce(closePanel, without))).toEqual([paneId(CHILD)])
    expect(setAside(arrangementOf(CHAT), paneId(CHAT))).toEqual(arrangementOf(CHAT))
  })
})

describe('a panel brought back', () => {
  const D = file('d.ts')
  const E = file('e.ts')
  /** Placed by hand, so each stands where it is said. */
  const put = (arrangement: Arrangement, ref: PanelRef, beside: PanelRef | null, edge: 'left' | 'right' | 'top' | 'bottom'): Arrangement =>
    placePanel(arrangement, ref, beside && paneId(beside), edge)
  const aside = (arrangement: Arrangement, ...refs: PanelRef[]): Arrangement => refs.map(paneId).reduce((all, id) => setAside(all, id), arrangement)
  const back = (arrangement: Arrangement, ...refs: PanelRef[]): Arrangement => refs.map(paneId).reduce(focusPanel, arrangement)
  const stands = (arrangement: Arrangement): Record<string, number[]> =>
    Object.fromEntries([CHAT, A, B, C, D, E, TERMINAL].flatMap((ref) => (at(arrangement, ref) === null ? [] : [[paneId(ref), at(arrangement, ref)!]])))

  /** CHAT | A over (B | C) | D, none of them as wide as another. */
  const six = ((): Arrangement => {
    const row = put(put(arrangementOf(CHAT), A, null, 'right'), D, null, 'right')
    const stacked = put(put(row, B, A, 'bottom'), C, B, 'right')
    return resizePanels(resizePanels(stacked, [], [0.2, 0.5, 0.3]), [1], [0.4, 0.6])
  })()
  const orders = (refs: readonly PanelRef[]): PanelRef[][] =>
    refs.length < 2 ? [[...refs]] : refs.flatMap((ref) => orders(refs.filter((each) => each !== ref)).map((rest) => [ref, ...rest]))

  it('stands where it stood, with the room it had, whichever others were set aside and in whatever order they come back', () => {
    for (const out of orders([A, B, C, D])) {
      const alone = aside(six, ...out)
      expect(standingPanels(alone).map(paneId)).toEqual([paneId(CHAT)])
      for (const way of orders(out)) expect(stands(back(alone, ...way))).toEqual(stands(six))
    }
    for (const ref of [CHAT, A, B, C, D]) expect(stands(back(aside(six, ref), ref))).toEqual(stands(six))
  })

  it('gives its room to all that stood with it, and takes no more from what was opened there since', () => {
    const row = resizePanels(put(put(arrangementOf(CHAT), A, null, 'right'), B, null, 'right'), [], [0.2, 0.6, 0.2])
    expect(stands(aside(row, A))).toEqual({ [paneId(CHAT)]: [0, 0, 50, 100], [paneId(B)]: [50, 0, 50, 100] })
    const since = put(aside(row, B), E, A, 'bottom')
    expect(stands(back(since, B))[paneId(B)]).toEqual([80, 0, 20, 100])
  })

  it('knows what it stood beside by what that shows now, and opens as anything else does where that is gone', () => {
    const row = put(arrangementOf(CHAT), A, null, 'left')
    const read = openPanel(aside(row, CHAT), B, { into: paneId(A) })
    expect(at(back(read, CHAT), CHAT)).toEqual([50, 0, 50, 100])
    expect(at(back(replaceSessions(aside(row, A), new Map([[CHAT.id, 9]])), A), A)).toEqual([0, 0, 50, 100])
    const gone = closePanel(openPanel(aside(row, A), TERMINAL, quiet()), paneId(CHAT))
    expect(at(back(gone, A), A)).toEqual([50, 0, 50, 100])
  })

  it('has the keyboard, and gives it to the panel used before it when it is set aside', () => {
    const used = back(six, B, D, A)
    expect(focus(aside(used, A))).toBe(paneId(D))
    expect(focus(aside(used, A, D))).toBe(paneId(B))
    expect(focus(back(aside(used, A, D), D))).toBe(paneId(D))
    expect(focus(aside(used, D))).toBe(paneId(A))
  })

  it('ends the zoom of the panel set aside, and is how a session shown again comes back', () => {
    expect(aside(zoomPanel(six, paneId(A)), A).zoomed).toBeNull()
    expect(stands(withOwnPanel(aside(six, CHAT), CHAT))).toEqual(stands(six))
  })

  it('goes to a window of its own from there, and back to where it stood, with the others left as they are', () => {
    const out = floatPanel(aside(six, A), paneId(A))
    expect([out.aside, out.floating.map(({ ref }) => ref), stands(out)]).toEqual([[], [A], stands(aside(six, A))])
    expect(at(dockPanel(out, paneId(A)), A)![1]).toBe(0)
    expect(focus(out)).toBe(focus(aside(six, A)))
  })

  it('is one of all the others, which leave the one to itself', () => {
    const one = setOthersAside(zoomPanel(six, paneId(C)), paneId(B))
    expect(standingPanels(one).map(paneId)).toEqual([paneId(B)])
    expect([focus(one), one.zoomed]).toEqual([paneId(B), null])
    expect(one.aside.toReversed()).toEqual([CHAT, A, C, D])
    expect(setOthersAside(one, paneId(B))).toBe(one)
  })

  it('is written down with where it stood, without what is not, and comes back from a row that has no such thing', () => {
    const page: PanelRef = { kind: 'browser', page: 4 }
    const out = aside(put(six, page, A, 'left'), A, C)
    const saved = JSON.parse(JSON.stringify(toSavedArrangement(out))) as SavedArrangement
    expect(JSON.stringify(saved)).not.toContain('browser')
    expect(stands(back(fromSavedArrangement(saved), A, C))).toEqual(stands(six))
    const { homes: _, ...older } = saved
    expect(at(back(fromSavedArrangement(older), A), A)).not.toBeNull()
  })
})

describe('opening a panel', () => {
  it('opens on the side of a panel that was asked for, not in the reused spot, and moves there when it is on show', () => {
    const one = openPanel(arrangementOf(CHAT), A, quiet())
    const below = { beside: paneId(CHAT), edge: 'bottom' } as const
    const split = openPanel(one, B, { maker: CHAT, at: below })
    expect(ids(split)).toHaveLength(3)
    expect(at(split, B)).toEqual([0, 50, 50, 50])
    expect(focus(split)).toBe(paneId(B))
    expect(marksOf(split, paneId(B))).toMatchObject({ maker: CHAT, spot: false, placed: true })
    expect(at(openPanel(one, A, { at: below }), A)).toEqual([0, 50, 100, 50])
  })

  it('opens beside its maker, and the next one takes its place until it is kept', () => {
    const one = openPanel(arrangementOf(CHAT), A, quiet())
    expect(at(one, CHAT)).toEqual([0, 0, 50, 100])
    expect(at(one, A)).toEqual([50, 0, 50, 100])
    expect(focus(one)).toBe(paneId(CHAT))

    const two = openPanel(one, B, quiet())
    expect(ids(two)).toEqual([CHAT, B].map(paneId))
    expect(at(two, B)).toEqual([50, 0, 50, 100])

    const three = openPanel(keepPanel(two, paneId(B)), C, quiet())
    expect(ids(three)).toEqual([CHAT, B, C].map(paneId))
    expect(at(three, C)).toEqual([50, 0, 50, 100])
  })

  it('opens a web page where the last thing opened was', () => {
    const page: PanelRef = { kind: 'browser', page: 1 }
    expect(ids(openPanel(openPanel(arrangementOf(CHAT), A, quiet()), page, quiet()))).toEqual([CHAT, page].map(paneId))
  })

  it('opens to keep, and keeps the one in the spot when it is opened so', () => {
    const kept = openPanel(arrangementOf(CHAT), A, { maker: CHAT, keep: true })
    expect(ids(openPanel(kept, B, { maker: CHAT }))).toEqual([CHAT, A, B].map(paneId))
    const spot = openPanel(arrangementOf(CHAT), A, { maker: CHAT })
    expect(marksOf(openPanel(spot, A, { maker: CHAT, keep: true }), paneId(A)).spot).toBe(false)
  })

  it("gives each maker its own spot, and opens a child's below the child", () => {
    const child = openPanel(arrangementOf(CHAT), CHILD, quiet())
    const both = openPanel(openPanel(child, A, quiet(CHILD)), B, quiet(CHAT))
    expect(at(both, CHAT)).toEqual([0, 0, 50, 100])
    expect(ids(both)).toEqual([CHAT, CHILD, B, A].map(paneId))
    expect(at(both, A)).toEqual([50, 50, 50, 50])
  })

  it('never puts a session or terminal in the spot, and shares a stack evenly', () => {
    const three = [CHILD, OTHER, TERMINAL].reduce((all, ref) => openPanel(all, ref, quiet()), arrangementOf(CHAT))
    expect(at(three, CHILD)).toEqual([50, 0, 50, 33])
    expect(at(three, OTHER)).toEqual([50, 33, 50, 33])
    expect(at(three, TERMINAL)).toEqual([50, 67, 50, 33])
  })

  it('leaves a stack as it was when one opened in it closes', () => {
    const two = openPanel(openPanel(arrangementOf(CHAT), A, quiet()), CHILD, quiet())
    const sized = resizePanels(two, [1], [0.3, 0.7])
    let after = sized
    for (let turn = 0; turn < 5; turn += 1) after = closePanel(openPanel(after, TERMINAL, quiet()), paneId(TERMINAL))
    expect(at(after, A)).toEqual(at(sized, A))
    expect(at(after, CHILD)).toEqual(at(sized, CHILD))

    // The first of three gives its room to both, and what a person placed gets none.
    const three = openPanel(two, TERMINAL, quiet())
    expect(at(closePanel(three, paneId(A)), CHILD)).toEqual([50, 0, 50, 50])
    const placed = placePanel(three, B, paneId(TERMINAL), 'bottom')
    expect(at(closePanel(placed, paneId(CHILD)), B)).toEqual(at(placed, B))
  })

  it('focuses what is on show already, a terminal by its host and start', () => {
    const open = openPanel(openPanel(arrangementOf(CHAT), TERMINAL, quiet()), A, quiet())
    const again = openPanel(open, { ...TERMINAL, id: 77 } as PanelRef, { maker: CHAT })
    expect(ids(again)).toEqual(ids(open))
    expect(focus(again)).toBe(paneId(TERMINAL))
    expect(openPanel(open, A, quiet())).toBe(open)
  })

  it('does not take the panel a person is in from under them', () => {
    const reading = openPanel(arrangementOf(CHAT), A, { maker: CHAT })
    const more = openPanel(reading, B, quiet())
    expect(ids(more)).toEqual([CHAT, A, B].map(paneId))
    expect(focus(more)).toBe(paneId(A))
    expect(ids(openPanel(reading, B, { maker: CHAT }))).toEqual([CHAT, B].map(paneId))
  })

  it('opens the first panel of an empty arrangement', () => {
    expect(ids(openPanel(EMPTY_ARRANGEMENT, A))).toEqual([paneId(A)])
  })
})

describe('by hand', () => {
  it('never moves or shrinks what a person placed', () => {
    const open = openPanel(arrangementOf(CHAT), A, quiet())
    const placed = placePanel(open, OTHER, paneId(A), 'bottom')
    const moved = placePanel(placed, A, null, 'top')
    const where = [at(moved, A), at(moved, OTHER)]
    const more = [B, CHILD, TERMINAL].reduce((all, ref) => openPanel(all, ref, quiet()), moved)
    expect([at(more, A), at(more, OTHER)]).toEqual(where)
    expect(ids(more)).toHaveLength(6)
  })

  it('takes a moved panel out of the spot, and keeps its maker', () => {
    const moved = placePanel(openPanel(arrangementOf(CHAT), A, quiet()), A, paneId(CHAT), 'left')
    expect(at(moved, A)).toEqual([0, 0, 50, 100])
    expect(marksOf(moved, paneId(A))).toMatchObject({ maker: CHAT, spot: false, placed: true, listed: false })
  })

  it('leaves a panel dropped on itself, or on nothing here', () => {
    const open = openPanel(arrangementOf(CHAT), A, quiet())
    expect(placePanel(open, A, paneId(A), 'left')).toBe(open)
    expect(placePanel(open, B, paneId(C), 'left')).toBe(open)
    expect(ids(placePanel(EMPTY_ARRANGEMENT, B, null, 'left'))).toEqual([paneId(B)])
  })

  it('resizes a split', () => {
    const open = openPanel(arrangementOf(CHAT), A, quiet())
    expect(at(resizePanels(open, [], [0.7, 0.3]), A)).toEqual([70, 0, 30, 100])
  })

  it('closes a panel into the room beside it, and shows a session closed out of its own again', () => {
    const open = openPanel(arrangementOf(CHAT), A, quiet())
    const closed = closePanel(open, paneId(CHAT))
    expect(at(closed, A)).toEqual([0, 0, 100, 100])
    expect(Object.keys(closed.marks)).toEqual([paneId(A)])
    const back = withOwnPanel(closed, CHAT)
    expect(at(back, CHAT)).toEqual([0, 0, 50, 100])
    expect(focus(back)).toBe(paneId(CHAT))
    expect(withOwnPanel(open, CHAT)).toBe(open)
    expect(ids(closePanel(closed, paneId(A)))).toEqual([])
  })
})

describe('zoom', () => {
  const open = zoomPanel(openPanel(arrangementOf(CHAT), A, quiet()), paneId(CHAT))

  it('draws one panel, and puts the others back', () => {
    expect(drawnPanels(open)).toEqual([CHAT])
    expect(drawnPanels(zoomPanel(open, paneId(CHAT)))).toEqual([CHAT, A])
  })

  it('outlasts what an agent opens, and ends when another is focused or it closes', () => {
    expect(openPanel(open, TERMINAL, quiet()).zoomed).toBe(paneId(CHAT))
    expect(focusPanel(open, paneId(A)).zoomed).toBeNull()
    expect(closePanel(open, paneId(CHAT)).zoomed).toBeNull()
  })
})

describe('out in a window', () => {
  const open = openPanel(arrangementOf(CHAT), A, quiet())
  const out = floatPanel(open, paneId(A))
  const PLACE = { x: -1200, y: 40, width: 900, height: 640, state: 'maximized' } as const

  it('leaves its place to the others, belongs here still, and goes back where it stood', () => {
    expect(at(out, CHAT)).toEqual([0, 0, 100, 100])
    expect([focus(out), drawnPanels(out).map(paneId), ids(out)]).toEqual([paneId(CHAT), [paneId(CHAT)], [CHAT, A].map(paneId)])
    const back = dockPanel(out, paneId(A))
    expect([at(back, A), back.floating, focus(back)]).toEqual([[50, 0, 50, 100], [], paneId(A)])
  })

  it('may be all there is, and stands on the left of what was opened since', () => {
    const none = floatPanel(out, paneId(CHAT))
    expect([drawnPanels(none), focus(none), ids(none)]).toEqual([[], null, [A, CHAT].map(paneId)])
    expect(sessionInFocus(none)).toEqual(CHAT)
    const back = dockPanel(openPanel(none, B, quiet()), paneId(CHAT))
    expect([at(back, CHAT), at(back, B)]).toEqual([[0, 0, 50, 100], [50, 0, 50, 100]])
  })

  it('keeps where its window has got to', () => {
    expect(out.floating[0]!.window).toBeNull()
    expect(floatPanel(out, paneId(A), PLACE).floating[0]!.window).toEqual(PLACE)
    expect(floatPanel(out, paneId(A))).toBe(out)
  })

  it('takes neither the keyboard nor the zoom of the panels here, and is not opened twice', () => {
    const zoomed = zoomPanel(openPanel(out, B, quiet()), paneId(CHAT))
    expect(focusPanel(zoomed, paneId(A))).toBe(zoomed)
    expect(zoomPanel(zoomed, paneId(A))).toBe(zoomed)
    expect(ids(openPanel(out, A, { maker: CHAT }))).toEqual(ids(out))
    expect(panelToward(out, paneId(CHAT), 'right')).toBeNull()
  })

  it('comes back from what is kept with its window, and one kept from inside the window among the others', () => {
    const saved = toSavedArrangement(floatPanel(out, paneId(A), PLACE))
    expect(fromSavedArrangement(saved).floating).toEqual([{ ref: A, window: PLACE, home: { beside: paneId(CHAT), edge: 'right' } }])
    // Never moved: it opens wherever a window does.
    expect(fromSavedArrangement(toSavedArrangement(out)).floating[0]!.window).toBeNull()

    const { window: _, ...inside } = saved.floating[0]!
    const back = fromSavedArrangement({ ...saved, floating: [inside], floatFocused: paneId(A) })
    expect([back.floating, at(back, A), focus(back)]).toEqual([[], [50, 0, 50, 100], paneId(A)])
    expect(focus(fromSavedArrangement({ ...saved, floating: [inside] }))).toBe(paneId(CHAT))
  })
})

describe('as things change', () => {
  it('puts a session that was taken up again where the ended one stood, once, and renames makers', () => {
    const open = zoomPanel(openPanel(openPanel(arrangementOf(CHAT), A, quiet()), sessionRef(8), quiet()), paneId(CHAT))
    const next = replaceSessions(open, new Map([[1, 8]]))
    expect(ids(next)).toEqual([sessionRef(8), A].map(paneId))
    expect(at(next, sessionRef(8))).toEqual([0, 0, 50, 100])
    expect(next.zoomed).toBe(paneId(sessionRef(8)))
    expect(marksOf(next, paneId(A)).maker).toEqual(sessionRef(8))
    expect(replaceSessions(open, new Map([[1, 8]]), 'h-build')).toBe(open)
  })

  it('drops what is gone, and takes a change that keeps the panel the same', () => {
    const open = openPanel(arrangementOf(CHAT), TERMINAL, quiet())
    expect(ids(dropGone(open, (ref) => ref.kind !== 'terminal'))).toEqual([paneId(CHAT)])
    const changed = refreshPanels(open, (ref) => (ref.kind === 'terminal' ? { ...ref, pterm: 10 } : ref))
    expect(panelsOf(changed)[1]).toMatchObject({ pterm: 10 })
    expect(refreshPanels(open, (ref) => (ref.kind === 'terminal' ? { ...ref, id: 6 } : ref))).toBe(open)
  })

  it("finds the session a person's next panel is for", () => {
    const open = openPanel(openPanel(arrangementOf(CHAT), CHILD, quiet()), A, { maker: CHILD })
    expect(sessionInFocus(open)).toEqual(CHILD)
    expect(sessionInFocus(focusPanel(open, paneId(CHAT)))).toEqual(CHAT)
    expect(sessionInFocus(EMPTY_ARRANGEMENT)).toBeNull()
  })

  it('moves an arrangement to the new id of its owner', () => {
    const all = new Map([['old', 1], ['new', 2], ['other', 3]])
    expect([...renameOwner(all, 'old', 'new')]).toEqual([['new', 1], ['other', 3]])
    expect(renameOwner(all, 'gone', 'new')).toBe(all)
  })

  it('numbers every panel anew', () => {
    const open = openPanel(arrangementOf(CHAT), CHILD, quiet())
    const next = renumbered(open, 20)
    expect(next.tiled.places.map((place) => place.id)).toEqual([20, 21])
    expect(next.tiled.nextId).toBe(22)
    expect(at(next, CHILD)).toEqual(at(open, CHILD))
  })
})

describe("the host's list", () => {
  const listed = (ref: PanelRef, kept = false): ListedPanel => ({ ref, maker: CHAT, kept })
  const base = arrangementOf(CHAT)

  it('changes nothing when the host could not be asked', () => {
    expect(settleListed(base, null)).toBe(base)
  })

  it('opens what another device opened without the keyboard, and closes what it closed', () => {
    const open = settleListed(base, [listed(A), listed(TERMINAL)])
    expect(ids(open)).toEqual([CHAT, A, TERMINAL].map(paneId))
    expect(focus(open)).toBe(paneId(CHAT))
    expect(ids(settleListed(open, [listed(TERMINAL)]))).toEqual([CHAT, TERMINAL].map(paneId))
  })

  it('leaves what the host has not listed yet, or never does', () => {
    const open = openPanel(openPanel(base, CHILD, quiet()), A, quiet())
    expect(ids(settleListed(open, []))).toEqual(ids(open))
  })

  it('puts the next one in the spot where the last one was replaced elsewhere', () => {
    const first = resizePanels(settleListed(base, [listed(A)]), [], [0.7, 0.3])
    const next = settleListed(first, [listed(B)])
    expect(ids(next)).toEqual([CHAT, B].map(paneId))
    expect(at(next, B)).toEqual([70, 0, 30, 100])
  })

  it('keeps two that share a spot, and settles', () => {
    const list = [listed(A), listed(B)]
    const both = settleListed(base, list)
    expect(ids(both)).toEqual([CHAT, A, B].map(paneId))
    expect(settleListed(both, list)).toBe(both)
  })

  it('keeps here what was kept elsewhere', () => {
    const open = settleListed(settleListed(base, [listed(A)]), [listed(A, true)])
    expect(marksOf(open, paneId(A)).spot).toBe(false)
  })
})

describe('back and forward in a panel', () => {
  const PAGE: PanelRef = { kind: 'browser', page: 4, address: 'https://example.com/a' }
  const read = (...refs: PanelRef[]): Arrangement => refs.reduce((now, ref) => openPanel(now, ref, quiet()), arrangementOf(CHAT))
  const shown = (arrangement: Arrangement): string => ids(arrangement).find((id) => id !== paneId(CHAT))!
  const step = (arrangement: Arrangement, way: typeof goBack, as?: PanelRef): Arrangement => way(arrangement, shown(arrangement), as)
  const counts = (arrangement: Arrangement) => trailLengths(arrangement, shown(arrangement))

  it('goes through what stood in the place, and something new drops what was ahead', () => {
    const back = step(step(read(A, B, C), goBack), goBack)
    expect([shown(back), counts(back)]).toEqual([paneId(A), { back: 0, forward: 2 }])
    expect(step(back, goBack)).toBe(back)
    const forward = step(back, goForward)
    expect([shown(forward), counts(forward)]).toEqual([paneId(B), { back: 1, forward: 1 }])
    const other = openPanel(forward, file('d.ts'), quiet())
    expect(counts(other)).toEqual({ back: 2, forward: 0 })
  })

  it('leaves the panel where it stands, reused or kept, with the focus it had', () => {
    const kept = focusPanel(keepPanel(read(A, B), paneId(B)), paneId(B))
    const back = goBack(kept, paneId(B))
    expect([focus(back), at(back, A)]).toEqual([paneId(A), at(kept, B)])
    expect(marksOf(back, paneId(A))).toMatchObject({ maker: CHAT, spot: false, listed: false })
    expect(focus(step(read(A, B), goBack))).toBe(paneId(CHAT))
    const out = floatPanel(read(A, B), paneId(B))
    expect(goBack(out, paneId(B)).floating.map(({ ref }) => ref)).toEqual([A])
  })

  it('has none in a session, a terminal, or a panel that stands by itself', () => {
    const both = openPanel(read(A), TERMINAL, quiet())
    for (const ref of [CHAT, TERMINAL, A]) expect(trailLengths(both, paneId(ref))).toEqual({ back: 0, forward: 0 })
  })

  it('goes past what is on show in a panel of its own', () => {
    const both = openPanel(read(A, B, C), B, { ...quiet(), keep: true })
    expect(trailLengths(both, paneId(C))).toEqual({ back: 1, forward: 0 })
    expect(ids(goBack(both, paneId(C)))).toEqual(expect.arrayContaining([A, B].map(paneId)))
  })

  it('holds the nearest things only, however long somebody reads on', () => {
    let now = read(...Array.from({ length: TRAIL_MAX + 5 }, (_, index) => file(`${String(index)}.ts`)))
    expect(counts(now).back).toBe(TRAIL_MAX)
    for (let index = 0; index < 3; index += 1) now = step(now, goBack)
    expect(counts(now)).toEqual({ back: TRAIL_MAX - 3, forward: 3 })
  })

  it('brings a web page back as the one opened at its address, and keeps none that has no address', () => {
    const left = read(PAGE, A)
    expect(nextOnTrail(left, paneId(A), 'back')).toEqual(PAGE)
    const back = step(left, goBack, { ...PAGE, page: 9 })
    expect([shown(back), counts(back)]).toEqual(['browser:9', { back: 0, forward: 1 }])
    expect(counts(read({ kind: 'browser', page: 5 }, A)).back).toBe(0)
  })

  it('forgets what is gone, but not a web page, which can be opened again', () => {
    const now = dropGone(read(A, PAGE, B, C), (ref) => ref.kind !== 'browser' && paneId(ref) !== paneId(B))
    expect(counts(now)).toEqual({ back: 2, forward: 0 })
    expect(nextOnTrail(now, paneId(C), 'back')).toEqual(PAGE)
  })

  it('is written down without the web pages in it, and is read without them', () => {
    const saved = toSavedArrangement(step(read(A, PAGE, B, C), goBack))
    const [mark] = Object.values(saved.marks).filter(({ trail }) => trail !== undefined)
    expect(mark!.trail).toEqual({ behind: [A], ahead: [C] })
    mark!.trail!.behind.push({ kind: 'page', address: 'https://example.com/a' })
    expect(counts(fromSavedArrangement(saved))).toEqual({ back: 1, forward: 1 })
    delete mark!.trail
    expect(counts(fromSavedArrangement(saved))).toEqual({ back: 0, forward: 0 })
  })

  it('forgets its web pages, and nothing else, when the browsing history is cleared', () => {
    const cleared = forgetWebPages(step(read(A, PAGE, B, PAGE, C), goBack))
    expect(shown(cleared)).toBe(paneId(PAGE))
    expect([nextOnTrail(cleared, paneId(PAGE), 'back'), nextOnTrail(cleared, paneId(PAGE), 'forward')]).toEqual([B, C])
    expect(counts(cleared)).toEqual({ back: 2, forward: 1 })
    const without = read(A, B)
    expect(forgetWebPages(without)).toBe(without)
  })
})

describe('tabs', () => {
  const D = file('d.ts')
  /** Each opened to stay: tabs of one panel beside the chat, the last in front. */
  const kept = (...refs: PanelRef[]): Arrangement => refs.reduce((now, ref) => openPanel(now, ref, { ...quiet(), keep: true }), arrangementOf(CHAT))
  /** The tabs of the panel that holds `ref`, by the letter of its file, the front one with a star. */
  const row = (arrangement: Arrangement, ref: PanelRef): string =>
    tabsOf(arrangement, paneId(ref))
      .map((each) => `${frontOf(arrangement, paneId(each)) === paneId(each) ? '*' : ''}${each.kind === 'file' ? each.path.at(-4)! : each.kind}`)
      .join(' ')
  const three = kept(A, B, C)

  it('are what is kept, in one panel, and the next thing opened is one more until it is replaced', () => {
    expect([row(three, A), standingPanels(three)]).toEqual(['a b *c', [CHAT, C]])
    const reading = openPanel(three, D, quiet())
    expect(row(reading, A)).toBe('a b c *d')
    const next = openPanel(reading, file('e.ts'), quiet())
    expect(row(next, A)).toBe('a b c *e')
    expect(ids(openPanel(next, D, { ...quiet(), keep: true }))).toHaveLength(6)
  })

  it('come in front when opened again, and the one in the reused spot is replaced wherever it is in the row', () => {
    const reading = openPanel(openPanel(kept(A), B, quiet()), C, { ...quiet(), keep: true })
    expect(row(focusPanel(reading, paneId(A)), A)).toBe('*a b c')
    expect(focus(focusPanel(reading, paneId(A)))).toBe(paneId(A))
    expect(row(openPanel(reading, D, quiet()), A)).toBe('a *d c')
  })

  it('open behind what a person is in, when they take no keyboard', () => {
    const inA = focusPanel(kept(A), paneId(A))
    const more = openPanel(inA, B, quiet())
    expect([row(more, A), focus(more), marksOf(more, paneId(B)).spot]).toEqual(['*a b', paneId(A), true])
    expect(row(openPanel(more, B, quiet()), A)).toBe('*a b')
    expect(row(openPanel(more, C, quiet()), A)).toBe('*a c')
    expect(row(openPanel(more, B, { maker: CHAT }), A)).toBe('a *b')
  })

  it("open in the panel used last of their maker's, and in none a person moved or of another session", () => {
    const moved = placePanel(kept(A), A, paneId(CHAT), 'left')
    expect(row(openPanel(moved, B, quiet()), B)).toBe('*b')
    expect(row(openPanel(three, D, quiet(OTHER)), D)).toBe('*d')
    const terminal = openPanel(three, TERMINAL, quiet())
    expect(row(terminal, TERMINAL)).toBe('*terminal')
  })

  it("never cover a folder's tree, and are none when a panel was asked for", () => {
    const tree: PanelRef = { kind: 'files', root: 'C:\\my work' }
    const beside = openPanel(kept(A), tree, { maker: CHAT, keep: true })
    expect(ids(beside)).toHaveLength(3)
    expect([row(beside, A), row(openPanel(beside, B, { maker: CHAT }), A)]).toEqual(['*a', 'a *b'])
    const covered = joinPanel(openPanel(beside, B, quiet()), paneId(tree), paneId(A))
    const next = openPanel(covered, C, { maker: CHAT })
    expect([row(next, A), row(next, C), marksOf(next, paneId(B)).spot]).toEqual(['a b *files', '*c', false])
    expect(row(openPanel(three, D, { maker: CHAT, keep: true, apart: true }), D)).toBe('*d')
  })

  it('open in the panel that was asked for, unless that runs something', () => {
    const terminal = openPanel(three, TERMINAL, quiet())
    expect(row(openPanel(terminal, D, { ...quiet(), into: paneId(A) }), A)).toBe('a b c *d')
    expect(marksOf(openPanel(three, D, { ...quiet(), into: paneId(A) }), paneId(D)).spot).toBe(false)
    expect(row(openPanel(terminal, D, { ...quiet(), into: paneId(TERMINAL) }), TERMINAL)).toBe('*terminal')
  })

  it('close to the one after, or before for the last, and the last tab closes the panel', () => {
    const inB = zoomPanel(focusPanel(three, paneId(B)), paneId(B))
    const closed = closePanel(inB, paneId(B))
    expect([row(closed, A), focus(closed), closed.zoomed]).toEqual(['a *c', paneId(C), paneId(C)])
    expect(row(closePanel(closed, paneId(C)), A)).toBe('*a')
    expect(row(closePanel(closed, paneId(A)), C)).toBe('*c')
    expect(ids([A, C].map(paneId).reduce(closePanel, closed))).toEqual([paneId(CHAT)])
  })

  it('come with their panel when it is moved, floated or set aside, and back', () => {
    expect(row(placePanel(three, C, paneId(CHAT), 'left'), A)).toBe('a b *c')
    const out = floatPanel(three, paneId(C))
    expect([row(out, A), out.floating.length]).toEqual(['a b *c', 1])
    expect(row(focusPanel(out, paneId(A)), A)).toBe('*a b c')
    expect(at(dockPanel(focusPanel(out, paneId(A)), paneId(A)), A)).toEqual([50, 0, 50, 100])
    const aside = setAside(three, paneId(C))
    expect([standingPanels(aside), row(aside, A)]).toEqual([[CHAT], 'a b *c'])
    expect(standingPanels(focusPanel(aside, paneId(B)))).toEqual([CHAT, B])
    const instead = setAside(openPanel(three, TERMINAL, quiet()), paneId(C), paneId(TERMINAL))
    expect([row(instead, TERMINAL), row(instead, A)]).toEqual(['*terminal', 'a b *c'])
  })

  it('are a panel of their own when they are taken out, beside the panel they were in or another', () => {
    const below = placeTab(three, C, paneId(C), 'bottom')
    expect([row(below, A), row(below, C), at(below, C)]).toEqual(['a *b', '*c', [50, 50, 50, 50]])
    expect(row(placePanel(three, A, paneId(CHAT), 'left'), B)).toBe('b *c')
    expect(marksOf(below, paneId(C))).toMatchObject({ maker: CHAT, placed: true })
    expect(marksOf(below, paneId(B)).placed).toBe(false)
    const out = floatPanel(three, paneId(A))
    expect([out.floating.map(({ ref }) => ref), row(out, B)]).toEqual([[A], 'b *c'])
  })

  it('are what a panel dropped on another becomes, with its own, but never a session or a terminal', () => {
    const apart = placeTab(placeTab(three, A, null, 'left'), B, null, 'left')
    const joined = joinPanel(apart, paneId(B), paneId(C))
    expect([row(joined, C), focus(joined), row(joined, A)]).toEqual(['c *b', paneId(B), '*a'])
    expect(row(joinPanel(joined, paneId(B), paneId(A)), A)).toBe('a c *b')
    expect(row(joinPanel(joined, paneId(B), paneId(A), { alone: true }), A)).toBe('a *b')
    expect(joinPanel(apart, paneId(CHAT), paneId(C))).toBe(apart)
    expect(joinPanel(apart, paneId(C), paneId(CHAT))).toBe(apart)
  })

  it('each have their own trail', () => {
    const read = openPanel(openPanel(kept(A), B, quiet()), C, quiet())
    expect([trailLengths(read, paneId(C)).back, trailLengths(read, paneId(A)).back]).toEqual([1, 0])
    const back = goBack(focusPanel(read, paneId(A)), paneId(C))
    expect(row(back, A)).toBe('*a b')
  })

  it('leave the one with the keyboard in front after a change somebody else made', () => {
    const inC = focusPanel(three, paneId(C))
    const after = focusStays(inC, focusPanel(inC, paneId(A)))
    expect([row(after, A), focus(after)]).toEqual(['a b *c', paneId(C)])
    expect(row(bringTab(three, paneId(A)), A)).toBe('*a b c')
  })

  it('are as many as one panel holds, and the oldest makes room', () => {
    const many = kept(...Array.from({ length: TABS_MAX + 2 }, (_, index) => file(`${String(index)}.ts`)))
    expect(tabsOf(many, paneId(file('9.ts')))).toHaveLength(TABS_MAX)
    expect(ids(many)).not.toContain(paneId(file('1.ts')))
  })

  it('are written down with their trails, but for a web page', () => {
    const page: PanelRef = { kind: 'browser', page: 4, address: 'https://example.com/a' }
    const open = openPanel(openPanel(openPanel(kept(A), B, quiet()), C, quiet()), page, { ...quiet(), keep: true })
    expect(row(open, A)).toBe('a c *browser')
    const back = fromSavedArrangement(toSavedArrangement(open))
    expect([row(back, A), trailLengths(back, paneId(C)).back, marksOf(back, paneId(C)).spot]).toEqual(['a *c', 1, true])
    expect(toSavedArrangement(kept(A)).tabs).toBeUndefined()
  })

  describe('of a plugin that keeps its pages in one panel', () => {
    const page = (tab: string): PanelRef => ({ kind: 'plugin', plugin: 'notes', tab, params: {}, title: null })
    const open = (now: Arrangement, tab: string, how: { keep?: boolean; maker?: SessionRef } = {}): Arrangement =>
      openPanel(now, page(tab), { maker: CHAT, strip: true, ...how })
    const names = (now: Arrangement): string[] =>
      tabsOf(now, ids(now).find((id) => id.startsWith('plugin:'))!).flatMap((ref) =>
        ref.kind === 'plugin' ? [`${frontOf(now, paneId(ref)) === paneId(ref) ? '*' : ''}${ref.tab}`] : []
      )

    it('are its pages, apart from what its session reads and whoever opens the next', () => {
      const both = open(open(openPanel(arrangementOf(CHAT), A, quiet()), 'board'), 'one')
      expect([row(both, A), names(both)]).toEqual(['*a', ['*one']])
      const kept = open(open(both, 'one', { keep: true }), 'two', { maker: OTHER })
      expect(names(kept)).toEqual(['one', '*two'])
      expect(row(openPanel(kept, B, quiet()), B)).toBe('*b')
    })

    it('open there wherever the panel has been put, and a page taken out is a panel as any other', () => {
      const out = floatPanel(open(open(arrangementOf(CHAT), 'board', { keep: true }), 'one'), paneId(page('one')))
      expect(names(open(out, 'two'))).toEqual(['board', '*two'])
      const apart = placeTab(open(open(arrangementOf(CHAT), 'board', { keep: true }), 'one'), page('one'), null, 'left')
      expect(names(open(apart, 'two', { keep: true }))).toEqual(['*one'])
      expect(tabsOf(open(apart, 'two', { keep: true }), paneId(page('two')))).toEqual([page('board'), page('two')])
    })

    it('are read from a build that kept them in a panel of a kind of its own', () => {
      const pages = ['board', 'one', 'two'].map((tab) => ({ tab, params: {}, title: null }))
      const strip = { kind: 'plugin-pages' as const, plugin: 'notes', pages, active: pluginPageId('notes', pages[1]!) }
      const rest = toSavedArrangement(arrangementOf(CHAT))
      const saved: SavedArrangement = {
        ...rest,
        tiled: { root: { axis: 'row', sizes: [0.5, 0.5], children: [{ panes: [CHAT], activeId: null }, { panes: [strip], activeId: 'plugin-pages:notes' }] }, focused: 1 },
        zoomed: 'plugin-pages:notes',
        marks: { 'plugin-pages:notes': { maker: CHAT, trail: { behind: [{ ...strip, pages: [{ ...pages[0]!, tab: 'old' }], active: null }], ahead: [] } } }
      }
      const back = fromSavedArrangement(saved)
      expect([names(back), back.zoomed, focus(back)]).toEqual([['board', '*one', 'two'], paneId(page('one')), paneId(page('one'))])
      expect(nextOnTrail(back, paneId(page('one')), 'back')).toEqual(page('old'))
      expect(names(open(back, 'four'))).toEqual(['board', 'one', 'two', '*four'])
    })
  })
})
