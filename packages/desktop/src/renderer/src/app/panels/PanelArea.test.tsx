import { act, cleanup, createEvent, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { useEffect, useState } from 'react'
import { beforeEach, expect, it, vi } from 'vitest'
import { arrangementOf, drawnPanels, focusedPanel, focusPanel, openPanel, paneId, sessionRef, setAside, tabsOf, zoomPanel, type Arrangement, type PanelRef } from '@floti/core/types'
import { PANEL_MIME } from '@floti/ui'
import { createPanelBodies, PanelBody } from './panelBody'
import { PanelArea, type PanelAreaProps, type PanelView } from './PanelArea'

vi.mock('../bridge', () => import('../bridge.testkit'))

const FILE: PanelRef = { kind: 'file', root: '/work', path: '/work/a.ts' }
const beside = openPanel(arrangementOf(sessionRef(1)), FILE, { maker: sessionRef(1) })

beforeEach(() => {
  vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} })
})

type Given = 'out' | 'onShowWindow' | 'onReturn' | 'minimized' | 'onRestore' | 'onMinimized'
type AreaProps = Omit<PanelAreaProps, 'views' | 'bodies' | Given> &
  Partial<Pick<PanelAreaProps, Given>> & { viewOf: (ref: PanelRef, isFocused: boolean) => PanelView }

/** The area with what its panels show, as the window draws them beside it. */
function Area({ viewOf, ...props }: AreaProps): React.JSX.Element {
  const [bodies] = useState(createPanelBodies)
  const focused = focusedPanel(props.arrangement)
  const views = new Map(drawnPanels(props.arrangement).map((ref) => [paneId(ref), viewOf(ref, focused !== null && paneId(focused) === paneId(ref))]))
  const out = props.out ?? new Set<string>()
  return (
    <>
      <PanelArea onShowWindow={vi.fn()} onReturn={vi.fn()} minimized={[]} onRestore={vi.fn()} onMinimized={vi.fn()} {...props} out={out} views={views} bodies={bodies} />
      {[...views].map(([id, { body }]) =>
        out.has(id) ? null : (
          <PanelBody key={id} id={id} bodies={bodies} onPress={() => props.onFocus(id)}>
            {body}
          </PanelBody>
        )
      )}
    </>
  )
}

function show(start: Arrangement, more: Partial<AreaProps> = {}) {
  const did = { onBeside: vi.fn(), onKeep: vi.fn(), onZoom: vi.fn(), onFloat: vi.fn(), onClose: vi.fn(), bodyRef: vi.fn() }
  function Window(): React.JSX.Element {
    const [arrangement, setArrangement] = useState(start)
    return (
      <Area
        arrangement={arrangement}
        viewOf={(ref, isFocused) => ({
          subject: { name: ref.kind, icon: { kind: 'file' }, owner: null, facts: [], ...(ref.kind === 'terminal' ? { apart: 'terminal 2', state: 'waiting' as const } : {}) },
          body: <button type="button">{`${ref.kind} ${isFocused ? 'focused' : ''}`}</button>
        })}
        change={setArrangement}
        onFocus={(id) => setArrangement((current) => focusPanel(current, id))}
        onResize={vi.fn()}
        onResizing={vi.fn()}
        onDragging={vi.fn()}
        gap={0}
        {...did}
        {...more}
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

it('draws a panel that takes another’s place anew, so that nothing of the old one has the keyboard', () => {
  const [one, two] = [1, 2].map((id): PanelRef => ({ kind: 'terminal', id, path: '/work' })) as [PanelRef, PanelRef]
  const start = openPanel(openPanel(arrangementOf(sessionRef(1)), one, { maker: sessionRef(1) }), two, { maker: sessionRef(1) })
  const now = { comes: (): void => undefined }
  function Window(): React.JSX.Element {
    const [arrangement, setArrangement] = useState(setAside(start, paneId(two)))
    useEffect(() => void (now.comes = () => setArrangement(setAside(start, paneId(one), paneId(two)))), [])
    const none = vi.fn()
    return (
      <Area
        arrangement={arrangement}
        viewOf={(ref) => ({ subject: { name: paneId(ref), icon: { kind: 'file' }, owner: null, facts: [] }, body: <input /> })}
        {...{ change: none, onBeside: none, onFocus: none, onKeep: none, onZoom: none, onFloat: none, onClose: none, onResize: none, onResizing: none, onDragging: none, bodyRef: none }}
        gap={0}
      />
    )
  }
  render(<Window />)
  const old = panel('terminal:1').getByRole('textbox')
  old.focus()
  act(() => now.comes())
  expect(old.isConnected).toBe(false)
  expect(document.activeElement).toBe(screen.getByRole('region', { name: 'terminal:2' }))
})

it('says which panel is current, what tells one apart and its state, and what a divider parts', () => {
  const terminal: PanelRef = { kind: 'terminal', id: 1, path: '/work' }
  show(openPanel(arrangementOf(sessionRef(1)), terminal, { maker: sessionRef(1) }))
  const current = (name: string) => screen.getByRole('region', { name }).getAttribute('aria-current')
  expect([current('session'), current('terminal, terminal 2, needs you')]).toEqual([null, 'true'])
  expect(screen.getByRole('separator', { name: 'Between session and terminal' })).toBeDefined()
})

it('draws the zoomed panel alone, with a way back', async () => {
  const { onZoom } = show(zoomPanel(beside, 'session:1'))
  expect(screen.getAllByRole('region')).toHaveLength(1)
  await userEvent.click(screen.getByRole('button', { name: 'Restore panels' }))
  expect(onZoom).toHaveBeenCalledWith('session:1')
})

it('floats any panel, the only one too, where it is asked to', async () => {
  const { onFloat } = show(beside)
  await userEvent.click(panel('file').getByRole('button', { name: 'Float' }))
  expect(onFloat.mock.calls[0]![0]).toBe(paneId(FILE))
  cleanup()
  const alone = show(arrangementOf(sessionRef(1)))
  await userEvent.click(panel('session').getByRole('button', { name: 'Float' }))
  expect(alone.onFloat.mock.calls[0]![0]).toBe('session:1')
})

it('says that a panel is in its own window, with ways to it and back', async () => {
  const [onShowWindow, onReturn] = [vi.fn(), vi.fn()]
  show(beside, { out: new Set([paneId(FILE)]), onShowWindow, onReturn })
  expect(panel('file').getByText('In its own window')).toBeDefined()
  expect(panel('file').queryByRole('button', { name: 'Float' })).toBeNull()
  await userEvent.click(panel('file').getByRole('button', { name: 'Show' }))
  await userEvent.click(panel('file').getByRole('button', { name: 'Return' }))
  expect([onShowWindow.mock.calls, onReturn.mock.calls]).toEqual([[[paneId(FILE)]], [[paneId(FILE)]]])
  expect(panel('session').queryByText('In its own window')).toBeNull()
})

it('has nothing to zoom in a panel alone', () => {
  show(arrangementOf(sessionRef(1)))
  expect(screen.queryByRole('button', { name: 'Zoom' })).toBeNull()
})

it('minimizes a panel by its header, the others by its menu, and neither when it is alone', async () => {
  const onMinimized = vi.fn()
  show(beside, { onMinimized })
  await userEvent.click(panel('file').getByRole('button', { name: 'Minimize' }))
  expect(screen.getAllByRole('region').map((each) => each.getAttribute('aria-label'))).toEqual(['session'])
  expect(onMinimized).toHaveBeenCalledOnce()
  expect(screen.queryByRole('button', { name: 'Minimize' })).toBeNull()
  cleanup()
  show(focusPanel(beside, 'session:1'))
  await userEvent.click(panel('file').getAllByRole('button', { name: 'More' })[0]!)
  await userEvent.click(screen.getByRole('menuitem', { name: 'Minimize others' }))
  expect(screen.getAllByRole('region').map((each) => each.getAttribute('aria-label'))).toEqual(['file'])
})

it('has the minimized panels under the others, by dragging one onto the strip, and out of it to a side of one', async () => {
  const terminal: PanelRef = { kind: 'terminal', id: 1, path: '/work' }
  const start = setAside(openPanel(beside, terminal, { maker: sessionRef(1) }), 'terminal:1')
  function Window(): React.JSX.Element {
    const [arrangement, setArrangement] = useState(start)
    const none = vi.fn()
    const subject = (ref: PanelRef) => ({ name: ref.kind, icon: { kind: 'file' as const }, owner: null, facts: [] })
    return (
      <Area
        arrangement={arrangement}
        viewOf={(ref) => ({ subject: subject(ref), body: null })}
        minimized={arrangement.aside.map((ref) => ({ id: paneId(ref), subject: subject(ref) }))}
        change={setArrangement}
        {...{ onBeside: none, onFocus: none, onKeep: none, onZoom: none, onFloat: none, onClose: none, onResize: none, onResizing: none, onDragging: none, bodyRef: none }}
        gap={0}
      />
    )
  }
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue(new DOMRect(0, 0, 1000, 1000))
  render(<Window />)
  const strip = () => screen.getByRole('region', { name: 'Minimized panels' })
  const inStrip = (): (string | null)[] => within(strip()).getAllByRole('button').map((each) => each.textContent)
  const drag = async (from: HTMLElement, onto: () => HTMLElement): Promise<void> => {
    const dataTransfer = { types: [PANEL_MIME], getData: () => 'it', setData: vi.fn(), setDragImage: vi.fn() }
    const target = (): HTMLElement => onto().querySelector<HTMLElement>('[data-drop-target]')!
    fireEvent.dragStart(from, { dataTransfer })
    await waitFor(() => expect(target().className).toContain('pointer-events-auto'))
    for (const type of ['dragEnter', 'dragOver', 'drop'] as const) {
      const event = createEvent[type](target(), { dataTransfer })
      Object.defineProperties(event, { clientX: { value: 990 }, clientY: { value: 500 } })
      fireEvent(target(), event)
    }
    fireEvent.pointerDown(window)
  }
  expect(inStrip()).toEqual(['terminal'])
  await drag(screen.getByRole('heading', { name: 'file' }).closest<HTMLElement>('[draggable]')!, strip)
  expect(inStrip()).toContain('file')
  await drag(within(strip()).getByRole('button', { name: 'terminal' }), () => screen.getByRole('region', { name: 'session' }))
  expect(inStrip()).toEqual(['file'])
  expect(screen.getByRole('separator', { name: 'Between session and terminal' })).toBeDefined()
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
  show(beside, { onDropIn })
  drag(targetOf('session'), 'dragEnter', 'dragOver')
  expect(within(targetOf('session')).getByRole('status').textContent).toBe('Open on the right')
  drag(targetOf('session'), 'drop')
  expect(onDropIn).toHaveBeenCalledWith('session:2', 'session:1', 'right')
  cleanup()
  show(beside)
  drag(targetOf('session'), 'dragEnter', 'dragOver')
  expect(within(targetOf('session')).getByRole('status').textContent).toBe('')
})

it('makes a tab of a panel let go on another’s header, and a panel of a tab let go beside one', async () => {
  const NOTE: PanelRef = { kind: 'file', root: '/work', path: '/work/b.ts' }
  const start = openPanel(openPanel(beside, FILE, { keep: true }), NOTE, { maker: sessionRef(1), keep: true, apart: true })
  const latest = { now: start }
  const name = (ref: PanelRef): string => (ref.kind === 'file' ? ref.path.slice(-4) : ref.kind)
  const subject = (ref: PanelRef) => ({ name: name(ref), icon: { kind: 'file' as const }, owner: null, facts: [] })
  function Window(): React.JSX.Element {
    const [arrangement, setArrangement] = useState(start)
    useEffect(() => void (latest.now = arrangement))
    const none = vi.fn()
    return (
      <Area
        arrangement={arrangement}
        viewOf={(ref) => {
          const tabs = tabsOf(arrangement, paneId(ref))
          return {
            subject: subject(ref),
            body: null,
            ...(tabs.length > 1 && { tabs: { tabs: tabs.map((tab) => ({ id: paneId(tab), subject: subject(tab), replacedNext: false })), front: paneId(ref), onShow: none, onClose: none } })
          }
        }}
        change={setArrangement}
        {...{ onBeside: none, onFocus: none, onKeep: none, onZoom: none, onFloat: none, onClose: none, onResize: none, onResizing: none, onDragging: none, bodyRef: none }}
        gap={0}
      />
    )
  }
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    return new DOMRect(0, 0, 1000, this.hasAttribute('data-panel-header') ? 48 : 1000)
  })
  render(<Window />)
  const drag = async (from: HTMLElement, onto: string, clientX: number, clientY: number): Promise<void> => {
    const data = new Map<string, string>()
    const dataTransfer = { types: [PANEL_MIME], getData: (type: string) => data.get(type) ?? '', setData: (type: string, value: string) => data.set(type, value), setDragImage: vi.fn() }
    const target = (): HTMLElement => screen.getByRole('region', { name: onto }).querySelector('[data-drop-target]')!
    fireEvent.dragStart(from, { dataTransfer })
    await waitFor(() => expect(target()).not.toBeNull())
    for (const type of ['dragEnter', 'dragOver', 'drop'] as const) {
      const event = createEvent[type](target(), { dataTransfer })
      Object.defineProperties(event, { clientX: { value: clientX }, clientY: { value: clientY } })
      fireEvent(target(), event)
    }
  }
  const panels = (): string[][] => drawnPanels(latest.now).map((ref) => tabsOf(latest.now, paneId(ref)).map(name))
  expect(panels()).toEqual([['session'], ['a.ts'], ['b.ts']])
  await drag(screen.getByRole('heading', { name: 'b.ts' }).closest<HTMLElement>('[draggable]')!, 'a.ts', 500, 20)
  expect(panels()).toEqual([['session'], ['a.ts', 'b.ts']])
  fireEvent.pointerDown(window)
  await drag(screen.getByRole('tab', { name: 'a.ts' }), 'b.ts', 500, 990)
  expect(panels()).toEqual([['session'], ['b.ts'], ['a.ts']])
})
