import { act, fireEvent, render } from '@testing-library/react'
import { StrictMode, useEffect, useState, type JSX } from 'react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { FloatingWindow } from '@floti/core/types'
import { useOwnWindow, type OwnWindow } from '@floti/ui'
import { bridge } from '../bridge.testkit'
import { panelWindowName } from './flotiWindows'
import { createPanelBodies, PanelBody, PanelSlot, type PanelBodies } from './panelBody'
import { createPanelWindowKeeper, type PanelOut, type PanelWindowKeeper } from './panelWindowKeeper'

vi.mock('../bridge', () => import('../bridge.testkit'))

const PLACE = { bounds: null, state: 'normal' } as const
const AT: FloatingWindow = { x: 10, y: 20, width: 800, height: 600, state: 'normal' }
const made = vi.fn()

function Notes(): JSX.Element {
  const [draft, setDraft] = useState('')
  const view = useOwnWindow()
  useEffect(() => made(), [])
  return (
    <div data-testid="scroller">
      <input aria-label="Draft" value={draft} onChange={(event) => setDraft(event.target.value)} />
      <p data-testid="stands">{view === window ? 'at home' : 'away'}</p>
    </div>
  )
}

let bodies: PanelBodies
let keeper: PanelWindowKeeper
/** The windows main would make, in order: other documents, whose styles have loaded. */
let children: OwnWindow[]
const did = { onReturn: vi.fn(), onMoved: vi.fn() }

beforeEach(() => {
  vi.clearAllMocks()
  bridge.reset()
  children = []
  let count = 0
  bridge.answer('panelWindow:open', () => `floti-panel-${String((count += 1))}`)
  vi.spyOn(window, 'open').mockImplementation(() => {
    const child = document.body.appendChild(document.createElement('iframe')).contentWindow as OwnWindow
    children.push(child)
    return child
  })
  bodies = createPanelBodies()
  keeper = createPanelWindowKeeper(bodies)
  keeper.actWith(did)
})
afterEach(() => {
  act(() => keeper.settle([]))
  vi.restoreAllMocks()
  document.body.replaceChildren()
  document.head.replaceChildren()
  delete document.documentElement.dataset['theme']
})

/** Floti's window with panel `a` in it, and that panel alone. */
const Window = (): JSX.Element => (
  <>
    <PanelSlot id="a" bodies={bodies} />
    <PanelBody id="a" bodies={bodies}>
      <Notes />
    </PanelBody>
  </>
)
const inputIn = (view: Window): HTMLInputElement | null => view.document.querySelector('input')
const out = (id: string, more: Partial<PanelOut> = {}): PanelOut => ({ id, window: AT, title: 'Notes', ...more })
const settle = (...all: PanelOut[]): Promise<void> => act(async () => keeper.settle(all))
/** As the arrangements say that it is out. */
const said = (): void => keeper.settle([out('a', { window: null })])
const float = (commit: () => void = said): Promise<void> => act(() => keeper.float('a', PLACE, commit))

it('moves a panel to a window of its own and back, with its draft, its scroll and the keyboard', async () => {
  render(<Window />, { wrapper: StrictMode })
  made.mockClear()
  const input = inputIn(window)!
  fireEvent.change(input, { target: { value: 'half a thought' } })
  input.parentElement!.scrollTop = 40
  input.focus()

  const commit = vi.fn(() => {
    expect(inputIn(children[0]!)).toBe(input)
    said()
  })
  await float(commit)
  await settle(out('a', { window: null }))
  const [child] = children as [OwnWindow]
  expect(commit).toHaveBeenCalledOnce()
  expect(bridge.sent('panelWindow:show')).toEqual([{ name: 'floti-panel-1', quiet: false }])
  expect([child.document.title, child.document.activeElement]).toEqual(['Notes', input])
  expect(child.document.querySelector('p')?.textContent).toBe('away')
  fireEvent.change(input, { target: { value: 'a whole thought' } })

  await settle()
  expect(bridge.sent('panelWindow:close')).toEqual([{ name: 'floti-panel-1' }])
  expect(inputIn(window)?.value).toBe('a whole thought')
  expect(document.querySelector('p')?.textContent).toBe('at home')
  expect(input.parentElement!.scrollTop).toBe(40)
  expect(made).not.toHaveBeenCalled()
})

it('has the panel put back when somebody closes its window, which goes only once it is out', async () => {
  render(<Window />)
  await float()
  await act(async () => bridge.emit('panelWindow:closing', { name: 'another' }))
  expect(did.onReturn).not.toHaveBeenCalled()
  await act(async () => bridge.emit('panelWindow:closing', { name: 'floti-panel-1' }))
  expect(did.onReturn).toHaveBeenCalledExactlyOnceWith('a')
  expect(bridge.sent('panelWindow:close')).toEqual([])
  await settle()
  expect(inputIn(window)).not.toBeNull()
  expect(bridge.sent('panelWindow:close')).toHaveLength(1)
  expect(panelWindowName(children[0]!)).toBeUndefined()
})

it('opens the windows of the last run where they were, quietly, once Floti can say what they show', async () => {
  await settle(out('a', { title: null }))
  expect(bridge.invoked('panelWindow:open')).toEqual([])
  await settle(out('a'))
  await settle(out('a'))
  const { state, ...bounds } = AT
  expect(bridge.invoked('panelWindow:open')).toEqual([{ bounds, state }])
  expect(bridge.sent('panelWindow:show')).toEqual([{ name: 'floti-panel-1', quiet: true }])
  expect([...keeper.all().keys()]).toEqual(['a'])
})

it('leaves the panel where it is when main refuses a window, and puts back one from the last run', async () => {
  bridge.answer('panelWindow:open', () => null)
  render(<Window />)
  const commit = vi.fn()
  await float(commit)
  expect(commit).not.toHaveBeenCalled()
  expect(inputIn(window)).not.toBeNull()
  await settle(out('b'))
  expect(did.onReturn).toHaveBeenCalledExactlyOnceWith('b')
})

it('closes a window whose panel went while it was made', async () => {
  let answer = (_: string): void => undefined
  bridge.answer('panelWindow:open', () => new Promise<string>((resolve) => (answer = resolve)))
  await settle(out('a'))
  await settle()
  await act(async () => answer('late'))
  await vi.waitFor(() => expect(bridge.sent('panelWindow:close')).toEqual([{ name: 'late' }]))
  expect(keeper.all().size).toBe(0)
})

it('closes a window made for a panel that closed meanwhile, and floats that panel later', async () => {
  render(<Window />)
  await float(() => undefined)
  expect(bridge.sent('panelWindow:show')).toEqual([])
  expect(bridge.sent('panelWindow:close')).toEqual([{ name: 'floti-panel-1' }])
  expect(keeper.all().size).toBe(0)
  expect(inputIn(window)).not.toBeNull()
  await float()
  expect(bridge.sent('panelWindow:show')).toHaveLength(1)
})

it('keeps the window for the session that goes on from the one in it', async () => {
  await settle(out('session:1'))
  const window = keeper.all().get('session:1')
  await settle(out('session:9', { title: 'Resumed' }))
  expect(keeper.all().get('session:9')).toBe(window)
  expect(children).toHaveLength(1)
  expect(children[0]!.document.title).toBe('Resumed')
  expect(bridge.sent('panelWindow:close')).toEqual([])
})

it('keeps the window as another tab comes in front in it, though it never said where it is', async () => {
  await settle(out('a', { window: null }))
  await settle(out('b', { window: null }))
  expect(children).toHaveLength(1)
  expect([...keeper.all().keys()]).toEqual(['b'])
})

it('says where a window came to rest', async () => {
  await settle(out('a'))
  const { state, ...bounds } = AT
  bridge.emit('panelWindow:moved', { name: 'floti-panel-1', bounds, state: 'maximized' })
  expect(did.onMoved).toHaveBeenCalledExactlyOnceWith('a', { ...bounds, state: 'maximized' })
  expect(state).toBe('normal')
})

it('draws the window in the theme and styles Floti’s has now, in their order', async () => {
  document.documentElement.dataset['theme'] = 'night'
  const style = (text: string): HTMLStyleElement => {
    const made = document.createElement('style')
    made.textContent = text
    return made
  }
  const last = document.head.appendChild(style('b{}'))
  await settle(out('a'))
  const [child] = children as [OwnWindow]
  const styles = (): (string | null)[] => [...child.document.head.querySelectorAll('style')].map((each) => each.textContent)
  expect(styles()).toEqual(['b{}'])

  document.documentElement.dataset['theme'] = 'day'
  document.head.insertBefore(style('a{}'), last)
  last.textContent = 'c{}'
  await vi.waitFor(() => expect(styles()).toEqual(['a{}', 'c{}']))
  expect(child.document.documentElement.dataset['theme']).toBe('day')
})

it('moves a panel out quietly, with one change, or not at all when there is no window for it', async () => {
  render(<Window />)
  const commit = vi.fn(said)
  let moved: boolean | undefined
  await act(async () => (moved = await keeper.floatQuietly(['a'], commit)))
  expect([moved, commit.mock.calls.length]).toEqual([true, 1])
  expect(bridge.sent('panelWindow:show')).toEqual([{ name: 'floti-panel-1', quiet: true }])
  expect(inputIn(children[0]!)).not.toBeNull()

  await settle()
  commit.mockClear()
  vi.mocked(window.open).mockReturnValue(null)
  await act(async () => (moved = await keeper.floatQuietly(['a'], commit)))
  expect([moved, commit.mock.calls.length]).toEqual([false, 0])
  expect(inputIn(window)).not.toBeNull()
})
