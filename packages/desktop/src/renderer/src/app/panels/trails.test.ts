import { act, renderHook } from '@testing-library/react'
import { beforeEach, expect, it, vi } from 'vitest'
import { arrangementOf, openPanel, paneId, panelsOf, sessionRef, type Arrangement, type PanelRef } from '@floti/core/types'
import type { BrowserState } from '../../../../shared/ipc'
import { lastingAddress, useLearnAddresses, useTrails } from './trails'

vi.mock('../bridge', () => import('../bridge.testkit'))

const CHAT = sessionRef(1)
const NOTES: PanelRef = { kind: 'file', root: '/work', path: '/work/notes.md' }
const PAGE: PanelRef = { kind: 'browser', page: 3, address: 'https://example.com/a' }
const state = (id: number, more: Partial<BrowserState> = {}): BrowserState => ({ id, url: 'https://example.com/a', canGoBack: false, canGoForward: false, held: false, ...more }) as BrowserState

const browsers = { views: new Map<number, BrowserState>(), open: vi.fn(), back: vi.fn(), forward: vi.fn(), availability: { available: true } }
const scroll = { follow: vi.fn(), await: vi.fn() }
const keyboardToPanel = vi.fn()
const setOpening = vi.fn()

/** The window with these read one after another beside a session. */
function reading(...refs: PanelRef[]) {
  let arrangement = refs.reduce((now, ref) => openPanel(now, ref, { maker: CHAT, focus: false }), arrangementOf(CHAT))
  const { result } = renderHook(() => useTrails({ browsers: browsers as never, scroll, onBack: vi.fn(), setOpening, keyboardToPanel }))
  const shown = (): PanelRef => panelsOf(arrangement).find((ref) => ref.kind !== 'session')!
  const commit = (op: (now: Arrangement) => Arrangement): void => void (arrangement = op(arrangement))
  return { shown, trail: () => result.current.of(shown(), { arrangement, commit, isOut: false }), session: () => result.current.of(CHAT, { arrangement, commit, isOut: false }) }
}

beforeEach(() => {
  vi.clearAllMocks()
  browsers.views = new Map()
})

it('goes back to what was there, scrolled where it was, and forward again', () => {
  const panel = reading({ ...NOTES, path: '/work/a.md' }, NOTES)
  expect(panel.session()).toBeUndefined()
  expect(panel.trail()?.onForward).toBeUndefined()
  panel.trail()!.onBack!()
  expect(panel.shown()).toMatchObject({ path: '/work/a.md' })
  expect(scroll.await).toHaveBeenCalledExactlyOnceWith([paneId(panel.shown())])
  expect(keyboardToPanel).toHaveBeenCalledOnce()
  panel.trail()!.onForward!()
  expect(panel.shown()).toEqual(NOTES)
})

it('goes through a web page’s own addresses first, then to what the panel held before it', () => {
  browsers.views.set(3, state(3, { canGoBack: true }))
  const panel = reading(NOTES, PAGE)
  panel.trail()!.onBack!()
  expect(browsers.back).toHaveBeenCalledExactlyOnceWith(3)
  expect(panel.shown()).toEqual(PAGE)
  browsers.views.set(3, state(3))
  panel.trail()!.onBack!()
  expect(panel.shown()).toEqual(NOTES)
})

it('opens a web page that was closed at its address again, once however often it is pressed', async () => {
  browsers.open.mockResolvedValue(state(8))
  const panel = reading(PAGE, NOTES)
  const back = panel.trail()!.onBack!
  await act(async () => {
    back()
    back()
  })
  expect(browsers.open).toHaveBeenCalledExactlyOnceWith({ project: null, url: 'https://example.com/a', was: 3 })
  expect(panel.shown()).toEqual({ ...PAGE, page: 8 })
})

it('opens a page that was held to an agent’s reach held to it', async () => {
  browsers.open.mockResolvedValue(state(8, { held: true }))
  const panel = reading({ ...PAGE, held: true }, NOTES)
  await act(async () => panel.trail()!.onBack!())
  expect(browsers.open).toHaveBeenCalledExactlyOnceWith({ project: null, url: 'https://example.com/a', was: 3, forAgent: true })
  expect(panel.shown()).toEqual({ ...PAGE, page: 8, held: true })
})

it('says that a page is being opened until it is in its panel, so that it gets no other', async () => {
  let answer!: (page: BrowserState) => void
  browsers.open.mockReturnValue(new Promise((resolve) => (answer = resolve)))
  const panel = reading(PAGE, NOTES)
  const shownAtEnd: PanelRef[] = []
  setOpening.mockImplementation((isOpening: boolean) => void (isOpening || shownAtEnd.push(panel.shown())))
  await act(async () => panel.trail()!.onBack!())
  expect(setOpening.mock.calls).toEqual([[true]])
  await act(async () => answer(state(8)))
  expect(setOpening.mock.calls).toEqual([[true], [false]])
  expect(shownAtEnd).toEqual([{ ...PAGE, page: 8 }])
})

it('stays where it is when the web page cannot be opened', async () => {
  browsers.open.mockResolvedValue(null)
  const panel = reading(PAGE, NOTES)
  await act(async () => panel.trail()!.onBack!())
  expect(panel.shown()).toEqual(NOTES)
})

it('learns the address each web page is at, without who signs in there, and whether it is held to an agent’s reach', () => {
  let arrangement = openPanel(arrangementOf(CHAT), { kind: 'browser', page: 3 })
  const learn = (more: Partial<BrowserState>): void => {
    const views = new Map([[3, state(3, { url: 'https://me:secret@example.com/b?q=1', ...more })]])
    const held = panelsOf(arrangement)
    renderHook(() => useLearnAddresses(held, views, (op) => void (arrangement = op(arrangement))))
  }
  learn({ held: true })
  expect(panelsOf(arrangement).at(-1)).toEqual({ kind: 'browser', page: 3, address: 'https://example.com/b?q=1', held: true })
  learn({ held: false })
  expect(panelsOf(arrangement).at(-1)).toEqual({ kind: 'browser', page: 3, address: 'https://example.com/b?q=1' })
  expect(['about:blank', '', 'file:///etc/hosts'].map(lastingAddress)).toEqual([undefined, undefined, undefined])
})
