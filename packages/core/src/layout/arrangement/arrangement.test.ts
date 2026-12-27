import { describe, expect, it } from 'vitest'
import { paneId, sessionRef, type SessionRef } from '../panes'
import { placeRects } from '../tree'
import { pluginPageId, type PluginPage } from '../../plugins/tabs'
import { placePluginPage, type PluginPagesRef } from '../pluginPages'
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
  forgetWebPages,
  keepPanel,
  marksOf,
  openPanel,
  panelsOf,
  panelToward,
  tiledPlace,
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
  toSavedArrangement,
  fromSavedArrangement,
  goBack,
  goForward,
  nextOnTrail,
  replacePluginPage,
  trailLengths,
  TRAIL_MAX,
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
  const place = tiledPlace(arrangement.tiled, paneId(ref))
  if (place === undefined) return null
  const { x, y, width, height } = placeRects(arrangement.tiled.root).get(place.id)!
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

  describe('of a plugin that shows its pages in one', () => {
    const page = (tab: string): PluginPage => ({ tab, params: {}, title: null })
    const strip: PluginPagesRef = { kind: 'plugin-pages', plugin: 'notes', pages: [page('board')], active: pluginPageId('notes', page('board')) }
    const id = paneId(strip)
    const open = (now: Arrangement, tab: string, keep = false): Arrangement => replacePluginPage(now, id, (there) => placePluginPage(there, page(tab), keep))
    const tabs = (now: Arrangement): string[] =>
      panelsOf(now).flatMap((ref) => (ref.kind === 'plugin-pages' ? ref.pages.map((each) => (pluginPageId('notes', each) === ref.active ? `*${each.tab}` : each.tab)) : []))

    it('goes back through the pages that were in front, bringing one back in the place of the last', () => {
      const two = open(open(openPanel(arrangementOf(CHAT), strip, quiet()), 'one'), 'two')
      expect(tabs(two)).toEqual(['board', '*two'])
      const one = goBack(two, id)
      expect(tabs(one)).toEqual(['board', '*one'])
      const board = goBack(one, id)
      expect([tabs(board), trailLengths(board, id)]).toEqual([['*board', 'one'], { back: 0, forward: 2 }])
      expect(tabs(goForward(goForward(board, id), id))).toEqual(['board', '*two'])
    })

    it('leaves no step for the page that is in front already', () => {
      const now = open(openPanel(arrangementOf(CHAT), strip, quiet()), 'board', true)
      expect(trailLengths(now, id)).toEqual({ back: 0, forward: 0 })
    })
  })
})
