import { act, fireEvent, render, screen } from '@testing-library/react'
import { StrictMode, useEffect, useState, type JSX } from 'react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { useOwnWindow, type OwnWindow } from '@floti/ui'
import { bridge } from '../bridge.testkit'
import { createPanelBodies, PanelBody, PanelSlot } from './panelBody'
import { installPanelWindowCommand, type PanelWindowCommand } from './panelWindowCommand'

vi.mock('../bridge', () => import('../bridge.testkit'))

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

function Area({ bodies, column = 1, isDrawn = true, onPress }: { bodies: ReturnType<typeof createPanelBodies>; column?: number; isDrawn?: boolean; onPress?: () => void }): JSX.Element {
  useEffect(() => bodies.keep(isDrawn ? ['a'] : []), [bodies, isDrawn])
  return (
    <>
      {isDrawn && (
        <section key={column} data-panel="a" data-panel-focused="" aria-label="Notes" data-column={column}>
          <PanelSlot id="a" bodies={bodies} />
        </section>
      )}
      {isDrawn && (
        <PanelBody id="a" bodies={bodies} onPress={onPress}>
          <Notes />
        </PanelBody>
      )}
    </>
  )
}

/** The window that main would make: another document, whose styles have loaded. */
let child: OwnWindow
let bodies: ReturnType<typeof createPanelBodies>
let uninstall: () => void

beforeEach(() => {
  made.mockClear()
  bridge.reset()
  bridge.answer('panelWindow:open', () => 'floti-panel-1')
  child = document.body.appendChild(document.createElement('iframe')).contentWindow as OwnWindow
  vi.spyOn(window, 'open').mockReturnValue(child)
  bodies = createPanelBodies()
  uninstall = installPanelWindowCommand(bodies)
})
afterEach(() => {
  uninstall()
  vi.restoreAllMocks()
  document.body.replaceChildren()
  document.head.replaceChildren()
  delete document.documentElement.dataset['theme']
})

const command = (): PanelWindowCommand => (window as unknown as { panelWindow: PanelWindowCommand }).panelWindow
const away = (): HTMLInputElement | null => child.document.querySelector('input')

it('keeps what a panel shows when its place in the window is drawn anew', () => {
  const { rerender } = render(<Area bodies={bodies} />)
  fireEvent.change(screen.getByLabelText('Draft'), { target: { value: 'half a thought' } })
  rerender(<Area bodies={bodies} column={2} />)
  expect(screen.getByLabelText<HTMLInputElement>('Draft').value).toBe('half a thought')
  expect(screen.getByLabelText('Draft').closest('[data-column="2"]')).not.toBeNull()
  expect(made).toHaveBeenCalledTimes(1)
})

it('says a press in a panel before what is in it hears of it', () => {
  const onPress = vi.fn()
  render(<Area bodies={bodies} onPress={onPress} />)
  fireEvent.pointerDown(screen.getByLabelText('Draft'))
  expect(onPress).toHaveBeenCalledTimes(1)
})

it('moves a panel to a window of its own and back, with its draft, its scroll and the keyboard', async () => {
  render(<Area bodies={bodies} />, { wrapper: StrictMode })
  made.mockClear()
  const input = screen.getByLabelText<HTMLInputElement>('Draft')
  const scroller = screen.getByTestId('scroller')
  fireEvent.change(input, { target: { value: 'half a thought' } })
  scroller.scrollTop = 40
  input.focus()

  await act(() => command().out())
  expect(bridge.sent('panelWindow:show')).toEqual([{ name: 'floti-panel-1' }])
  expect(child.document.title).toBe('Notes')
  expect(away()).toBe(input)
  expect(child.document.activeElement).toBe(input)
  expect(child.document.querySelector('[data-testid="stands"]')?.textContent).toBe('away')
  fireEvent.change(input, { target: { value: 'a whole thought' } })

  act(() => command().back())
  expect(bridge.sent('panelWindow:close')).toEqual([{ name: 'floti-panel-1' }])
  expect(screen.getByLabelText<HTMLInputElement>('Draft').value).toBe('a whole thought')
  expect(screen.getByTestId('stands').textContent).toBe('at home')
  expect(screen.getByTestId('scroller').scrollTop).toBe(40)
  expect(made).not.toHaveBeenCalled()
})

it('takes the panel out of a window somebody closes before it lets the window go', async () => {
  render(<Area bodies={bodies} />)
  await act(() => command().out('a'))
  act(() => bridge.emit('panelWindow:closing', { name: 'another' }))
  expect(away()).not.toBeNull()
  act(() => bridge.emit('panelWindow:closing', { name: 'floti-panel-1' }))
  expect(away()).toBeNull()
  expect(bridge.sent('panelWindow:close')).toEqual([{ name: 'floti-panel-1' }])
})

it('closes the window of a panel that is closed', async () => {
  const { rerender } = render(<Area bodies={bodies} />)
  await act(() => command().out('a'))
  rerender(<Area bodies={bodies} isDrawn={false} />)
  expect(bridge.sent('panelWindow:close')).toEqual([{ name: 'floti-panel-1' }])
})

it('leaves the panel where it is when main refuses a window', async () => {
  bridge.answer('panelWindow:open', () => null)
  render(<Area bodies={bodies} />)
  expect(await command().out('a')).toBe(false)
  expect(window.open).not.toHaveBeenCalled()
  expect(screen.getByLabelText('Draft')).toBeTruthy()
})

it('draws the window in the theme and styles Floti’s has now, in their order', async () => {
  document.documentElement.dataset['theme'] = 'night'
  const style = (text: string): HTMLStyleElement => {
    const made = document.createElement('style')
    made.textContent = text
    return made
  }
  const last = document.head.appendChild(style('b{}'))
  render(<Area bodies={bodies} />)
  await act(() => command().out('a'))
  const styles = (): (string | null)[] => [...child.document.head.querySelectorAll('style')].map((each) => each.textContent)
  expect(styles()).toEqual(['b{}'])

  document.documentElement.dataset['theme'] = 'day'
  document.head.insertBefore(style('a{}'), last)
  last.textContent = 'c{}'
  await vi.waitFor(() => expect(styles()).toEqual(['a{}', 'c{}']))
  expect(child.document.documentElement.dataset['theme']).toBe('day')
})
