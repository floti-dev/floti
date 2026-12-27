import { describe, expect, it } from 'vitest'
import { paneId, paneRects, sessionRef, type PaneRect, type SessionRef } from '../panes'
import {
  arrangementOf,
  closePanel,
  dockPanel,
  drawnPanels,
  dropGone,
  EMPTY_ARRANGEMENT,
  floatPanel,
  focusedPanel,
  focusPanel,
  keepPanel,
  marksOf,
  openPanel,
  panelsOf,
  panelToward,
  placePanel,
  refreshPanels,
  renameOwner,
  renumbered,
  replaceSessions,
  resizePanels,
  setAside,
  standingPanels,
  sessionInFocus,
  settleListed,
  withOwnPanel,
  toggleFloat,
  zoomPanel,
  type Arrangement,
  type ListedPanel,
  type PanelRef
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
  const group = arrangement.tiled.groups.find((each) => each.activeId === paneId(ref))
  if (group === undefined) return null
  const { x, y, width, height } = paneRects(arrangement.tiled).get(group.id) as PaneRect
  return [x, y, width, height].map((part) => Math.round(part * 100))
}

describe('a panel set aside', () => {
  const three = openPanel(openPanel(arrangementOf(CHAT), CHILD, quiet()), TERMINAL, quiet())
  const without = setAside(three, paneId(CHILD))
  const standing = (arrangement: Arrangement): string[] => standingPanels(arrangement).map(paneId)

  it('is held without a place, and gets one again when it is opened or focused', () => {
    expect(standing(without)).toEqual([CHAT, TERMINAL].map(paneId))
    expect(ids(without)).toEqual([CHAT, TERMINAL, CHILD].map(paneId))
    expect(openPanel(without, CHILD, quiet())).toBe(without)
    const back = openPanel(without, CHILD, { maker: CHAT })
    expect(standing(back)).toEqual([CHAT, TERMINAL, CHILD].map(paneId))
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
    expect(at(three, B)).toEqual([50, 0, 50, 50])
    expect(at(three, C)).toEqual([50, 50, 50, 50])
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
    expect(marksOf(moved, paneId(A))).toEqual({ maker: CHAT, spot: false, placed: true, listed: false })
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

describe('floating', () => {
  const open = openPanel(arrangementOf(CHAT), A, quiet())
  const floats = floatPanel(open, paneId(A))

  it('lifts a panel out of the split and sets it back where it stood', () => {
    expect(at(floats, CHAT)).toEqual([0, 0, 100, 100])
    expect(focus(floats)).toBe(paneId(A))
    const docked = dockPanel(floats, paneId(A))
    expect(at(docked, A)).toEqual([50, 0, 50, 100])
    expect(docked.floating).toEqual([])
  })

  it('moves inside the arrangement only', () => {
    const moved = floatPanel(floats, paneId(A), { x: 0.9, y: -1, width: 0.5, height: 3 })
    expect(moved.floating[0]!.at).toEqual({ x: 0.5, y: 0, width: 0.5, height: 1 })
  })

  it('leaves the last tiled panel, and never floats over nothing', () => {
    expect(floatPanel(floats, paneId(CHAT))).toBe(floats)
    const alone = closePanel(floats, paneId(CHAT))
    expect(alone.floating).toEqual([])
    expect(at(alone, A)).toEqual([0, 0, 100, 100])
  })

  it('is lifted and set back by the same key', () => {
    expect(toggleFloat(open, paneId(A))).toEqual(floats)
    expect(toggleFloat(floats, paneId(A)).floating).toEqual([])
  })

  it('is on the way of an arrow by where it is, and reached by any when it stands right over the only other', () => {
    const [chat, a, b] = [CHAT, A, B].map(paneId)
    expect((['left', 'right', 'top', 'bottom'] as const).map((edge) => panelToward(floats, chat!, edge))).toEqual([a, a, a, a])
    expect(panelToward(floats, a!, 'left')).toBe(chat)

    // Chat on the left, B on the right, A over the line between them.
    const over = openPanel(floats, B, { maker: CHAT, at: { beside: chat!, edge: 'right' } })
    expect([panelToward(over, chat!, 'right'), panelToward(over, a!, 'right'), panelToward(over, b!, 'left')]).toEqual([a, b, a])
    expect(panelToward(over, a!, 'left')).toBe(chat)
    // Off to the far side it is no longer nearer than the one beside.
    const aside = floatPanel(over, a!, { x: 0.8, y: 0, width: 0.2, height: 0.3 })
    expect(panelToward(aside, chat!, 'right')).toBe(b)
    expect(panelToward(open, chat!, 'left')).toBeNull()
  })

  it('stands off from one that floats already, inside the arrangement, so that none hides another', () => {
    const files = ['a', 'b', 'c', 'd', 'e', 'f'].map((name) => file(`${name}.ts`))
    const many = files.reduce((now, ref) => floatPanel(openPanel(now, ref, { maker: CHAT, keep: true }), paneId(ref)), arrangementOf(CHAT))
    const places = many.floating.map((panel) => panel.at)
    expect(places).toHaveLength(6)
    for (const [index, { x, y, width, height }] of places.entries()) {
      expect(x >= 0 && y >= 0 && x + width <= 1 && y + height <= 1).toBe(true)
      for (const other of places.slice(0, index)) expect(Math.max(Math.abs(other.x - x), Math.abs(other.y - y))).toBeGreaterThan(0.04)
    }
  })

  it('is reached by arrows however the floating ones cover each other, and comes to the front', () => {
    const [a, b, c] = [A, B, C].map(paneId)
    const start = [A, B, C].reduce((now, ref) => openPanel(now, ref, { maker: CHAT, keep: true }), arrangementOf(CHAT))
    const exact = { x: 0.2, y: 0.15, width: 0.6, height: 0.7 }
    const near = { ...exact, x: 0.205 }
    for (const places of [[exact, exact, exact], [exact, near, exact], [exact, { ...exact, x: 0.05 }, { ...exact, x: 0.05 }]]) {
      const stacked = [a!, b!, c!].reduce((now, id, index) => floatPanel(now, id, places[index]), start)
      const reached = new Set<string>()
      const seen = new Set<string>()
      const from = [focusPanel(stacked, paneId(CHAT))]
      for (let now = from.pop(); now !== undefined; now = from.pop()) {
        const state = `${String(focus(now))} ${now.floating.map(({ id }) => id).join()}`
        if (seen.has(state)) continue
        seen.add(state)
        reached.add(focus(now)!)
        if (now.floatFocused !== null) expect(paneId(now.floating.at(-1)!.ref)).toBe(now.floatFocused)
        for (const edge of ['left', 'right', 'top', 'bottom'] as const) {
          const to = panelToward(now, focus(now)!, edge)
          if (to !== null) from.push(focusPanel(now, to))
        }
      }
      expect(reached).toEqual(new Set([paneId(CHAT), a, b, c]))
    }
  })

  it('raises the one in focus', () => {
    const two = floatPanel(openPanel(floats, B, { maker: CHAT }), paneId(B))
    expect(focusPanel(two, paneId(A)).floating.map((panel) => paneId(panel.ref))).toEqual([B, A].map(paneId))
    expect(focus(focusPanel(two, paneId(CHAT)))).toBe(paneId(CHAT))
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

  it('numbers every panel anew, the floating ones too', () => {
    const open = floatPanel(openPanel(openPanel(arrangementOf(CHAT), CHILD, quiet()), A, quiet(CHILD)), paneId(A))
    const next = renumbered(open, 20)
    expect(next.tiled.groups.map((group) => group.id)).toEqual([20, 21])
    expect(next.floating[0]!.id).toBe(22)
    expect(next.tiled.nextId).toBe(23)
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
