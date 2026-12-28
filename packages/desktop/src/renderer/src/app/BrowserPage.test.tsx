import { act, cleanup, render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { BrowserState } from '../../../shared/ipc'
import { bridge } from './bridge.testkit'
import { BrowserPage } from './BrowserPage'
import { useBrowsers } from './useBrowsers'

vi.mock('./bridge', () => import('./bridge.testkit'))

const page = (id: number, patch: Partial<BrowserState> = {}): BrowserState => ({
  id,
  url: `http://localhost:300${String(id)}/`,
  pendingUrl: null,
  refusedUrl: null,
  title: `Page ${String(id)}`,
  host: `localhost:300${String(id)}`,
  canGoBack: true,
  canGoForward: false,
  loading: false,
  problem: null,
  retryingUntil: null,
  zoomLevel: 0,
  width: 'full',
  errors: 0,
  devtoolsOpen: false,
  find: null,
  project: null,
  openedBy: null,
  openerSession: null,
  openerRunning: false,
  held: false,
  sharedWith: null,
  ...patch
})

/** Every page the window has, side by side, each in a place of its own. */
function SideBySide() {
  const browsers = useBrowsers()
  return [...browsers.views.keys()].map((id) => (
    <section key={id} aria-label={`Place ${String(id)}`}>
      <BrowserPage
        page={browsers.views.get(id)!}
        browsers={browsers}
        focusRequest={null}
        onFocusRequestDone={vi.fn()}
        searchEngine={null}
        canShare={false}
        consoleOpen={false}
        onToggleConsole={vi.fn()}
        onOpenExternal={vi.fn()}
        onClearHistory={vi.fn()}
      />
    </section>
  ))
}

beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe(): void {}
      disconnect(): void {}
    }
  )
  bridge.reset()
  bridge.answer('browser:console', () => [])
  bridge.answer('browser:suggest', ({ text }) => ({ text, items: [], completion: null, search: null }) as never)
  bridge.answer('browser:reload', ({ id }) => page(id))
  bridge.answer('browser:navigate', ({ id }) => page(id))
})
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

it('puts two pages on screen at once, each with a bar that works its own page', async () => {
  bridge.answer('browser:state', () => [page(1), page(2)])
  render(<SideBySide />)
  const second = within(await screen.findByRole('region', { name: 'Place 2' }))
  expect(new Set(bridge.sent('browser:bounds').map(({ id, visible }) => `${String(id)} ${String(visible)}`))).toEqual(new Set(['1 true', '2 true']))
  const user = userEvent.setup()
  await user.click(second.getByRole('button', { name: /^Reload/ }))
  expect(bridge.invoked('browser:reload')).toEqual([{ id: 2, hard: false }])
  const address = document.querySelector<HTMLInputElement>('[aria-label="Place 2"] [data-browser-address]')!
  await user.clear(address)
  await user.type(address, 'localhost:4000{Enter}')
  expect(bridge.invoked('browser:navigate')).toEqual([{ id: 2, input: 'localhost:4000' }])
  expect(document.querySelector<HTMLInputElement>('[aria-label="Place 1"] [data-browser-address]')!.value).toContain('localhost:3001')
})

it('keeps the view of a page sent nowhere yet off the screen, wherever its place goes', async () => {
  bridge.answer('browser:state', () => [page(1, { url: '', title: '', host: '' })])
  render(<SideBySide />)
  await screen.findByRole('region', { name: 'Place 1' })
  act(() => void window.dispatchEvent(new Event('resize')))
  const sent = bridge.sent('browser:bounds')
  expect(sent.length).toBeGreaterThan(1)
  expect(sent.every(({ visible }) => !visible)).toBe(true)
})
