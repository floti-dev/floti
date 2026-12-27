import { act, cleanup, fireEvent, render, within } from '@testing-library/react'
import type { JSX, ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { ArtifactView } from '../components/ArtifactView'
import { HostSwitch } from '../components/HostSwitch'
import { Menu } from '../components/Menu'
import { Overlay } from '../components/Overlay'
import { Tooltip, TOOLTIP_DELAY_MS } from '../components/Tooltip'
import { disposeArtifactFrames } from './artifactFrames'
import { overlayOpen, useOverlayOpen } from './overlay'
import { InWindow, isHTMLElement, type OwnWindow } from './ownWindow'

/** What a panel shows in a window of its own: drawn from here, in another document with classes of its own. */
let view: OwnWindow
const Away = ({ children }: { children: ReactNode }): JSX.Element => (
  <InWindow value={view}>{createPortal(children, view.document.body)}</InWindow>
)
const there = (): ReturnType<typeof within> => within(view.document.body)

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn()
  view = document.body.appendChild(document.createElement('iframe')).contentWindow as OwnWindow
  view.Element.prototype.scrollIntoView = vi.fn()
  Object.defineProperty(view, 'innerWidth', { value: 400 })
  Object.defineProperty(view, 'innerHeight', { value: 300 })
})
afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.restoreAllMocks()
  document.body.replaceChildren()
})

it('opens a menu in the window of what opened it, inside its edges, and closes it for a press there alone', () => {
  const onDismiss = vi.fn()
  const opener = view.document.body.appendChild(view.document.createElement('button'))
  opener.focus()
  const menu = render(
    <Away>
      <Menu label="More" at={{ x: 900, y: 20 }} entries={[{ kind: 'item', id: 'a', label: 'Reload' }]} onSelect={vi.fn()} onDismiss={onDismiss} />
    </Away>
  )
  const list = there().getByRole('menu', { name: 'More' })
  expect(document.querySelector('[role=menu]')).toBeNull()
  expect(list.style.left).toBe('392px')
  expect(view.document.activeElement).toBe(list)
  expect([overlayOpen(view), overlayOpen()]).toEqual([true, false])

  fireEvent.pointerDown(document.body)
  fireEvent.pointerDown(there().getByRole('menuitem', { name: 'Reload' }))
  expect(onDismiss).not.toHaveBeenCalled()
  fireEvent.pointerDown(view.document.body)
  expect(onDismiss).toHaveBeenCalledTimes(1)
  menu.unmount()
  expect(view.document.activeElement).toBe(opener)
  expect(overlayOpen(view)).toBe(false)
})

it('opens a dialog there, which has that window’s Escape and Tab and leaves this one its own', () => {
  const [near, far] = [vi.fn(), vi.fn()]
  render(
    <>
      <Overlay onDismiss={near}>
        <button>Here</button>
      </Overlay>
      <Away>
        <Overlay onDismiss={far}>
          <button>First</button>
          <button>Last</button>
        </Overlay>
      </Away>
    </>
  )
  const last = there().getByRole('button', { name: 'Last' })
  last.focus()
  expect(fireEvent.keyDown(last, { key: 'Tab' })).toBe(false)
  expect(view.document.activeElement).toBe(there().getByRole('button', { name: 'First' }))
  fireEvent.keyDown(last, { key: 'Escape' })
  expect([near, far].map((each) => each.mock.calls.length)).toEqual([0, 1])
  // The one drawn later is on top in its own window only.
  expect(fireEvent.keyDown(document.body, { key: 'Tab' })).toBe(false)
  expect(document.activeElement?.textContent).toBe('Here')
})

it('draws a tooltip there, and keeps it while the pointer is on parts of its control', () => {
  vi.useFakeTimers()
  render(
    <Away>
      <Tooltip says="Reload the page">
        <button>
          <i>R</i>
        </button>
      </Tooltip>
    </Away>
  )
  const button = there().getByRole('button')
  fireEvent.pointerOver(button)
  act(() => vi.advanceTimersByTime(TOOLTIP_DELAY_MS))
  expect(there().getByRole('tooltip').textContent).toBe('Reload the page')
  expect(document.querySelector('[role=tooltip]')).toBeNull()
  fireEvent.pointerOut(button, { relatedTarget: button.firstElementChild })
  expect(there().queryByRole('tooltip')).not.toBeNull()
  fireEvent.pointerOut(button, { relatedTarget: view.document.body })
  expect(there().queryByRole('tooltip')).toBeNull()
})

it('observes with that window’s observer, and with the next one’s once its panel moves', () => {
  const observed: string[] = []
  const observer = (name: string) =>
    class {
      observe = () => void observed.push(name)
      unobserve = () => undefined
      disconnect = () => void observed.push(`${name} ends`)
    }
  Object.assign(view, { ResizeObserver: observer('away') })
  vi.stubGlobal('ResizeObserver', observer('home'))
  const hosts = ['a', 'b'].map((id) => ({ id, name: id }))
  const drawn = (at: OwnWindow): JSX.Element => (
    <InWindow value={at}>
      <HostSwitch {...({ surface: 'Agents', host: 'a', hosts, onHostChange: vi.fn() } as unknown as Parameters<typeof HostSwitch>[0])} />
    </InWindow>
  )
  const { rerender } = render(drawn(view))
  expect(new Set(observed)).toEqual(new Set(['away']))
  observed.length = 0
  rerender(drawn(window))
  expect(new Set(observed)).toEqual(new Set(['away ends', 'home']))
  vi.unstubAllGlobals()
})

it('counts what is modal for each window by itself', () => {
  const Says = (): JSX.Element => <p>{useOverlayOpen() ? 'covered' : 'clear'}</p>
  render(
    <>
      <Says />
      <Away>
        <Says />
        <Overlay onDismiss={vi.fn()}>Name</Overlay>
      </Away>
    </>
  )
  expect(there().getByText('covered')).toBeTruthy()
  expect(within(document.body).getByText('clear')).toBeTruthy()
})

it('knows an element of any window', () => {
  const button = view.document.createElement('button')
  expect(button instanceof HTMLElement).toBe(false)
  expect([button, view.document, view, null].map(isHTMLElement)).toEqual([true, false, false, false])
})

it('says an artifact’s page tried to leave, when the window it shows in refused it', () => {
  render(
    <Away>
      <ArtifactView
        title="Build times"
        version={1}
        versions={null}
        page={{ phase: 'ready', url: 'floti-page://ab12/1/index.html' }}
        frame="artifact:away"
        compact={false}
        onVersion={vi.fn()}
        onRetry={vi.fn()}
        onLoaded={vi.fn()}
        asksWhom="To CI cache"
        onAsk={() => Promise.resolve(null)}
        onDelete={() => Promise.resolve(null)}
      />
    </Away>
  )
  fireEvent(view.document, Object.assign(new view.Event('securitypolicyviolation'), { effectiveDirective: 'frame-src' }))
  fireEvent.load(there().getByTitle('Build times'))
  expect(there().getByText('The page tried to open another address')).toBeTruthy()
  disposeArtifactFrames(() => true)
})

it('closes a dialog, and a menu, with the window they were opened in', () => {
  const [closed, dismissed] = [vi.fn(), vi.fn()]
  const Panel = ({ at }: { at: OwnWindow }): JSX.Element => (
    <InWindow value={at}>
      <Overlay onDismiss={closed}>
        <button>Save</button>
      </Overlay>
      <Menu label="More" at={{ x: 1, y: 1 }} entries={[{ kind: 'item', id: 'a', label: 'Reload' }]} onSelect={vi.fn()} onDismiss={dismissed} />
    </InWindow>
  )
  const { rerender } = render(<Panel at={view} />)
  expect([closed, dismissed].map((each) => each.mock.calls.length)).toEqual([0, 0])
  rerender(<Panel at={window} />)
  expect(closed).toHaveBeenCalled()
  expect(dismissed).toHaveBeenCalled()
})
