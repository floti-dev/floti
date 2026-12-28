import { createEvent, fireEvent, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { PanelStrip, stripThatFits, type PanelStripProps, type StripPanel } from './PanelStrip'
import type { PanelState } from './types'
import { PANEL_MIME } from './usePanelDrag'

const file = (id: string): StripPanel => ({ id, subject: { name: `${id}.md`, icon: { kind: 'file' }, owner: null, facts: [] } })
const session = (id: string, state: PanelState): StripPanel => ({ id, subject: { name: id, icon: { kind: 'session', backend: 'codex' }, state, owner: null, facts: [] } })

function show(panels: readonly StripPanel[], more: Partial<PanelStripProps> = {}) {
  const calls = { onRestore: vi.fn(), onFloat: vi.fn(), onClose: vi.fn(), onDragging: vi.fn() }
  return { ...calls, ...render(<PanelStrip panels={panels} {...calls} {...more} />) }
}
const inRow = (): (string | undefined)[] => [...document.querySelectorAll<HTMLElement>('[data-strip-panel]')].map((each) => each.dataset['stripPanel'])

beforeEach(() => {
  vi.stubGlobal('ResizeObserver', class { observe = vi.fn(); disconnect = vi.fn() })
})
afterEach(() => {
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

it('is not there while nothing is minimized', () => {
  expect(show([]).container.childElementCount).toBe(0)
})

it('says each with its session’s state, and in words when it needs the user, and restores it with a press', async () => {
  const { onRestore } = show([file('notes'), session('Slips', 'busy'), session('Labels', 'waiting')])
  screen.getByRole('button', { name: 'notes.md' })
  const [slips, labels] = ['Slips, working', 'Labels, needs you'].map((name) => screen.getByRole('button', { name }))
  expect(slips!.querySelector('[data-state-mark="busy"]')).not.toBeNull()
  expect(slips!.textContent).toBe('Slips')
  expect(labels!.textContent).toBe('LabelsNeeds you')
  await userEvent.click(labels!)
  expect(onRestore).toHaveBeenCalledExactlyOnceWith('Labels')
})

it('has a menu of what does not fit, and never one that needs the user', async () => {
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(100)
  vi.spyOn(Element.prototype, 'clientWidth', 'get').mockReturnValue(320)
  const { onRestore } = show([file('a'), file('b'), session('Slips', 'busy'), session('Labels', 'waiting')])
  expect(inRow()).toEqual(['a', 'Labels'])
  await userEvent.click(screen.getByRole('button', { name: '2 more' }))
  expect(screen.getAllByRole('menuitem').map((row) => row.textContent)).toEqual(['b.md', 'Slipsworking'])
  await userEvent.click(screen.getByRole('menuitem', { name: /Slips/ }))
  expect(onRestore).toHaveBeenCalledExactlyOnceWith('Slips')
})

it('gives the room to as many as fit, after those that stay', () => {
  const four = [100, 100, 100, 100]
  const last = (at: number): boolean => at === 3
  const none = (): boolean => false
  expect(stripThatFits(four, none, 406, 40)).toEqual([0, 1, 2, 3])
  expect(stripThatFits(four, none, 405, 40)).toEqual([0, 1, 2])
  expect(stripThatFits(four, last, 300, 40)).toEqual([0, 3])
  expect(stripThatFits(four, last, 90, 40)).toEqual([3])
  expect(stripThatFits(four, none, 90, 40)).toEqual([])
})

it('has the panel’s menu under a right-click, after Restore', async () => {
  const [onSelect, onRename] = [vi.fn(), vi.fn()]
  const own = { ...session('Slips', 'idle'), onRename, menu: { entries: [{ kind: 'item', id: 'end', label: 'End session' } as const], onSelect } }
  const { onRestore, onFloat, onClose } = show([own])
  const choose = async (name: string): Promise<void> => {
    fireEvent.contextMenu(screen.getByRole('button', { name: /^Slips/ }))
    await userEvent.click(screen.getByRole('menuitem', { name }))
  }
  fireEvent.contextMenu(screen.getByRole('button', { name: /^Slips/ }))
  expect(screen.getAllByRole('menuitem').map((row) => row.textContent)).toEqual(['Restore', 'Float', 'Rename', 'End session', 'Close panel'])
  for (const name of ['Restore', 'Float', 'End session', 'Close panel', 'Rename']) await choose(name)
  await userEvent.clear(screen.getByRole('textbox'))
  await userEvent.keyboard('Packing{Enter}')
  expect([onRestore, onFloat, onClose, onSelect, onRename].map((each) => each.mock.calls)).toEqual([[['Slips']], [['Slips']], [['Slips']], [['end']], [['Packing']]])
})

it('is dragged out of, and takes a panel only while one can be minimized', async () => {
  const { onDragging, rerender, onRestore, onFloat, onClose } = show([file('notes')])
  const setData = vi.fn()
  fireEvent.dragStart(screen.getByRole('button', { name: 'notes.md' }), { dataTransfer: { setData, setDragImage: vi.fn() } })
  expect(setData).toHaveBeenCalledWith(PANEL_MIME, 'notes')
  await waitFor(() => expect(onDragging).toHaveBeenCalledWith('notes'))

  const target = (): HTMLElement => document.querySelector<HTMLElement>('[data-drop-target]')!
  const drop = (): void => {
    for (const type of ['dragEnter', 'dragOver', 'drop'] as const) {
      fireEvent(target(), createEvent[type](target(), { dataTransfer: { types: [PANEL_MIME], getData: () => 'other' } }))
      if (type === 'dragOver') said.push(screen.getByRole('status').textContent)
    }
  }
  const said: (string | null)[] = []
  drop()
  const onDrop = vi.fn()
  rerender(<PanelStrip panels={[file('notes')]} {...{ onRestore, onFloat, onClose, onDragging, onDrop }} />)
  drop()
  expect(said).toEqual(['', 'Minimize'])
  expect(onDrop).toHaveBeenCalledOnce()
})
