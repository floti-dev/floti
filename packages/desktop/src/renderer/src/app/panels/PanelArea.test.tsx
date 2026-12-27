import { cleanup, createEvent, fireEvent, render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { useState } from 'react'
import { beforeEach, expect, it, vi } from 'vitest'
import { arrangementOf, focusPanel, openPanel, paneId, sessionRef, zoomPanel, type Arrangement, type PanelRef } from '@floti/core/types'
import { PANEL_MIME } from '@floti/ui'
import { PanelArea, type PanelAreaProps } from './PanelArea'

const FILE: PanelRef = { kind: 'file', root: '/work', path: '/work/a.ts' }
const beside = openPanel(arrangementOf(sessionRef(1)), FILE, { maker: sessionRef(1) })

beforeEach(() => {
  vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} })
})

function show(start: Arrangement, onDropIn?: PanelAreaProps['onDropIn']) {
  const did = { onBeside: vi.fn(), onKeep: vi.fn(), onZoom: vi.fn(), onClose: vi.fn(), bodyRef: vi.fn() }
  function Window(): React.JSX.Element {
    const [arrangement, setArrangement] = useState(start)
    return (
      <PanelArea
        arrangement={arrangement}
        viewOf={(ref, { focused, alone }) => ({
          subject: { name: ref.kind, icon: { kind: 'file' }, owner: null, facts: [] },
          body: <button type="button">{`${ref.kind} ${focused ? 'focused' : ''} ${alone ? 'alone' : ''}`}</button>
        })}
        besideOf={() => [{ kind: 'file' }]}
        change={setArrangement}
        onFocus={(id) => setArrangement((current) => focusPanel(current, id))}
        onResize={vi.fn()}
        onResizing={vi.fn()}
        onDragging={vi.fn()}
        gap={0}
        onDropIn={onDropIn}
        {...did}
      />
    )
  }
  render(<Window />)
  return did
}
const panel = (name: string) => within(screen.getByRole('region', { name }))

it('draws each panel under its header, and offers Keep only for the one the next would replace', async () => {
  const { onKeep, onClose, bodyRef } = show(beside)
  expect(panel('session').queryByRole('button', { name: 'Keep' })).toBeNull()
  await userEvent.click(panel('file').getByRole('button', { name: 'Keep' }))
  expect(onKeep).toHaveBeenCalledWith(paneId(FILE))
  await userEvent.click(panel('session').getByRole('button', { name: 'Close session' }))
  expect(onClose).toHaveBeenCalledWith('session:1')
  expect(bodyRef.mock.calls.map(([id]) => id as string)).toEqual(expect.arrayContaining(['session:1', paneId(FILE)]))
})

it('focuses a panel as it is pressed, before what is in it hears of it', () => {
  show(focusPanel(beside, 'session:1'))
  const button = panel('file').getByText(/^file/, { selector: 'button' })
  fireEvent.pointerDown(button)
  expect(button.textContent).toContain('focused')
  expect(panel('session').getByText(/^session/, { selector: 'button' }).textContent).not.toContain('focused')
})

it('draws the zoomed panel alone, with a way back', async () => {
  const { onZoom } = show(zoomPanel(beside, 'session:1'))
  expect(screen.getAllByRole('region')).toHaveLength(1)
  expect(screen.getByText(/alone/)).toBeDefined()
  await userEvent.click(screen.getByRole('button', { name: 'Restore panels' }))
  expect(onZoom).toHaveBeenCalledWith('session:1')
})

it('has nothing to zoom in a panel alone', () => {
  show(arrangementOf(sessionRef(1)))
  expect(screen.queryByRole('button', { name: 'Zoom' })).toBeNull()
})

it('takes a session from the sidebar beside a panel, and shows no place for one it cannot take', () => {
  const targetOf = (name: string): HTMLElement => screen.getByRole('region', { name }).querySelector<HTMLElement>('[data-drop-target]')!
  const drag = (target: HTMLElement, ...types: ('dragEnter' | 'dragOver' | 'drop')[]): void => {
    target.getBoundingClientRect = () => new DOMRect(0, 0, 800, 600)
    for (const type of types) {
      const event = createEvent[type](target, { dataTransfer: { types: [PANEL_MIME], getData: () => 'session:2' } })
      Object.defineProperties(event, { clientX: { value: 700 }, clientY: { value: 300 } })
      fireEvent(target, event)
    }
  }
  const onDropIn = vi.fn()
  show(beside, onDropIn)
  drag(targetOf('session'), 'dragEnter', 'dragOver')
  expect(within(targetOf('session')).getByRole('status').textContent).toBe('Open on the right')
  drag(targetOf('session'), 'drop')
  expect(onDropIn).toHaveBeenCalledWith('session:2', 'session:1', 'right')
  cleanup()
  show(beside)
  drag(targetOf('session'), 'dragEnter', 'dragOver')
  expect(within(targetOf('session')).getByRole('status').textContent).toBe('')
})
