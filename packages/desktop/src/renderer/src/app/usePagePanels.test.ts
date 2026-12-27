import { renderHook } from '@testing-library/react'
import { expect, it, vi } from 'vitest'
import type { PanelRef } from '@floti/core/types'
import type { BrowserState } from '../../../shared/ipc'
import type { PageOpening } from './useBrowsers'
import { drivenPages, usePagePanels } from './usePagePanels'

const page = (id: number, patch: Partial<BrowserState> = {}) =>
  ({ id, openedBy: null, openerSession: null, openerRunning: false, held: false, sharedWith: null, ...patch }) as BrowserState
const panel = (id: number): PanelRef => ({ kind: 'browser', page: id })

function mounted(first: { pages: BrowserState[]; held?: number[]; settled?: boolean; openings?: Map<number, PageOpening> }) {
  const place = vi.fn()
  const close = vi.fn()
  const props = ({ pages, held = [], settled = true, openings = new Map<number, PageOpening>() }: typeof first) => ({
    views: new Map(pages.map((each) => [each.id, each])),
    openings,
    held: held.map(panel),
    settled,
    place,
    close
  })
  const hook = renderHook(usePagePanels, { initialProps: props(first) })
  return { place, close, now: (next: typeof first) => hook.rerender(props(next)) }
}

it('opens one panel for a page that has none, once there is somewhere to put it', () => {
  const opening = { from: 1, background: true }
  const openings = new Map([[2, opening]])
  const { place, close, now } = mounted({ pages: [page(1), page(2)], held: [1], settled: false, openings })
  expect(place).not.toHaveBeenCalled()

  now({ pages: [page(1), page(2)], held: [1], openings })
  now({ pages: [page(1), page(2, { title: 'Loaded' })], held: [1], openings })
  expect(place.mock.calls).toEqual([[page(2), opening]])
  expect(close).not.toHaveBeenCalled()
})

it('closes a page once no arrangement holds it', () => {
  const { place, close, now } = mounted({ pages: [page(1), page(2)], held: [1, 2] })
  now({ pages: [page(1), page(2)], held: [2] })
  expect(close.mock.calls).toEqual([[1]])
  expect(place).not.toHaveBeenCalled()
})

it('keeps a page that a running session drives until the session is done with it', () => {
  const driven = page(1, { openerSession: 7, openerRunning: true })
  const shared = page(2, { sharedWith: { session: 7, name: 'alpha' } })
  const { close, now } = mounted({ pages: [driven, shared], held: [1, 2] })
  now({ pages: [driven, shared] })
  expect(close).not.toHaveBeenCalled()
  now({ pages: [page(1, { openerSession: 7 }), page(2)] })
  expect(close.mock.calls).toEqual([[1], [2]])
})

it('names the pages a session drives that no arrangement holds', () => {
  const named = { title: 'Costs', url: 'http://localhost:3000/', host: 'localhost:3000' }
  const pages = [
    page(1, { ...named, openerSession: 7, openerRunning: true }),
    page(2, { ...named, openerSession: 7, openerRunning: true }),
    page(3, { ...named, sharedWith: { session: 7, name: 'alpha' } }),
    page(4, { ...named, openerSession: 8, openerRunning: true }),
    page(5, { ...named, openerSession: 7 })
  ]
  const driven = drivenPages(7, new Map(pages.map((each) => [each.id, each])), [panel(1)], new Map([[3, 'data:3']]))
  expect(driven.map((each) => each.page)).toEqual([2, 3])
  expect(driven[0]).toEqual({ page: 2, name: 'Costs', site: 'localhost:3000', picture: null })
  expect(driven[1]?.picture).toBe('data:3')
})
