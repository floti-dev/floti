import { cleanup, createEvent, waitFor, fireEvent, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { PanelHeader, PanelWindowHeader, type PanelHeaderProps, type PanelPopup } from './PanelHeader'
import type { PanelSubject } from './types'
import { PANEL_MIME } from './usePanelDrag'

const child: PanelSubject = {
  name: 'Waveform',
  icon: { kind: 'session', backend: 'codex' },
  state: 'waiting',
  owner: 'Clip editor',
  facts: [],
  details: ['Child session', 'cove-web']
}

function show(more: Partial<PanelHeaderProps> = {}) {
  const calls = { onClose: vi.fn(), onMove: vi.fn(), onDragging: vi.fn() }
  return { ...calls, ...render(<PanelHeader subject={child} focused={false} carries="panel-1" {...calls} {...more} />) }
}

it('says a session by its name and state, and the rest of it under the pointer', () => {
  const { container } = show()
  const heading = screen.getByRole('heading', { name: 'Waveform' })
  expect(heading.title).toBe('Waveform\nClip editor, Child session, cove-web')
  expect([...container.querySelectorAll('[data-fact]')].map((fact) => fact.textContent)).toEqual(['Needs you'])
})

it('says that an artifact is public, before whose it is', () => {
  show({ subject: { name: 'Costs', icon: { kind: 'artifact' }, owner: 'CI cache', facts: ['Artifact'], isPublic: true } })
  expect(screen.getByTitle('CI cache, Artifact').parentElement?.textContent).toBe('PublicCI cache Artifact')
})

it('says a quiet state to a screen reader only', () => {
  show({ subject: { ...child, state: 'busy' } })
  expect(document.querySelector('[data-fact]')).toBeNull()
  expect(screen.getByText('working').className).toContain('sr-only')
})

it('offers only what the panel can do', () => {
  show()
  expect(screen.getAllByRole('button').map((each) => each.getAttribute('aria-label'))).toEqual(['Move Waveform', 'Close Waveform'])
})

it('goes back and forward before the name, dim where there is nowhere to go, and by its menu', async () => {
  const onBack = vi.fn()
  show({ trail: { onBack } })
  const [back, forward] = ['Back', 'Forward'].map((name) => screen.getByRole<HTMLButtonElement>('button', { name })) as [HTMLButtonElement, HTMLButtonElement]
  expect(back.compareDocumentPosition(screen.getByRole('heading')) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
  expect(forward.disabled).toBe(true)
  await userEvent.click(back)
  await userEvent.click(screen.getAllByRole('button', { name: 'Panel menu' })[0]!)
  await userEvent.click(await screen.findByRole('menuitem', { name: 'Back' }))
  expect(onBack).toHaveBeenCalledTimes(2)
})

it('does what its buttons say', async () => {
  const [onKeep, onZoom, onFloat, view] = [vi.fn(), vi.fn(), vi.fn(), vi.fn()]
  const { onClose } = show({ onKeep, onZoom, onFloat, zoomed: true, actions: [{ id: 'view', label: 'Terminal', icon: null, onPress: view }] })
  for (const name of ['Terminal', 'Keep', 'Float', 'Restore panels', 'Close Waveform']) await userEvent.click(screen.getByRole('button', { name }))
  for (const each of [view, onKeep, onFloat, onZoom, onClose]) expect(each).toHaveBeenCalledOnce()
})

it('has in its own window what the panel does, and a way back, but nothing of the other panels', async () => {
  const onReturn = vi.fn()
  render(<PanelWindowHeader subject={child} actions={[{ id: 'view', label: 'Terminal', icon: null, onPress: vi.fn() }]} onReturn={onReturn} />)
  expect(screen.getAllByRole('button').map((each) => each.getAttribute('aria-label') ?? each.textContent)).toEqual(['Terminal', 'Panel menu', 'Return'])
  await userEvent.click(screen.getByRole('button', { name: 'Return' }))
  expect(onReturn).toHaveBeenCalledOnce()
})

it('floats where it is let go outside the window, and not when something took it', async () => {
  const onFloat = vi.fn()
  show({ onFloat })
  Object.assign(window, { screenX: 0, screenY: 0, outerWidth: 800, outerHeight: 600 })
  const handle = screen.getByRole('heading').closest('[draggable]')!
  const drop = (x: number, dropEffect: string): void => {
    fireEvent.dragStart(handle, { dataTransfer: { setData: vi.fn(), setDragImage: vi.fn() } })
    const event = createEvent.dragEnd(handle, { dataTransfer: { dropEffect } })
    Object.defineProperties(event, { screenX: { value: x }, screenY: { value: 100 } })
    fireEvent(handle, event)
  }
  for (const [x, effect] of [[400, 'none'], [900, 'move'], [900, 'none']] as const) drop(x, effect)
  await waitFor(() => expect(onFloat).toHaveBeenCalledExactlyOnceWith({ x: 900, y: 100 }))
})

it('has everything but the cross in one menu too, for a narrow panel', async () => {
  const [onKeep, onBeside] = [vi.fn(), vi.fn()]
  show({ onKeep, onBeside })
  const more = screen.getByRole('button', { name: 'More' })
  await userEvent.click(more)
  await userEvent.click(screen.getByRole('menuitem', { name: 'Keep' }))
  expect(onKeep).toHaveBeenCalledOnce()
  expect(screen.queryByRole('menu')).toBeNull()
  await userEvent.click(more)
  await userEvent.click(screen.getByRole('menuitem', { name: 'Open beside' }))
  expect(onBeside).toHaveBeenCalledOnce()
  await userEvent.click(screen.getByRole('button', { name: 'Open beside' }))
  expect(onBeside).toHaveBeenCalledTimes(2)
})

it('has its own actions in its menu too, for the narrowest panel, and opens what they open from there', async () => {
  const onPress = vi.fn()
  const popup = ({ anchorRef, onDismiss }: PanelPopup) => (
    <div role="dialog" aria-label={`From ${anchorRef.current?.getAttribute('aria-label') ?? ''}`}>
      <button onClick={onDismiss}>Done</button>
    </div>
  )
  show({
    actions: [
      { id: 'view', label: 'Terminal', icon: null, onPress },
      { id: 'share', label: 'Share', icon: null, popup }
    ],
    onZoom: vi.fn(),
    menu: { entries: [{ kind: 'item', id: 'end', label: 'End session' }], onSelect: vi.fn() }
  })
  const all = screen.getByRole('button', { name: 'Panel menu' })
  await userEvent.click(all)
  expect(screen.getAllByRole('menuitem').map((row) => row.textContent)).toEqual(['Terminal', 'Share', 'Zoom', 'End session'])
  await userEvent.click(screen.getByRole('menuitem', { name: 'Terminal' }))
  expect(onPress).toHaveBeenCalledOnce()
  await userEvent.click(all)
  await userEvent.click(screen.getByRole('menuitem', { name: 'Share' }))
  screen.getByRole('dialog', { name: 'From Panel menu' })
  await userEvent.click(screen.getByRole('button', { name: 'Done' }))
  expect(screen.queryByRole('dialog')).toBeNull()
  await userEvent.click(screen.getByRole('button', { name: 'Share' }))
  screen.getByRole('dialog', { name: 'From Share' })
  await userEvent.click(screen.getByRole('button', { name: 'Share' }))
  expect(screen.queryByRole('dialog')).toBeNull()
})

it('is minimized between Float and Zoom, in a narrow panel by its own button and no menu, and the others by its menu', async () => {
  const [onMinimize, onMinimizeOthers] = [vi.fn(), vi.fn()]
  show({ onFloat: vi.fn(), onMinimize, onMinimizeOthers, onZoom: vi.fn() })
  const names = screen.getAllByRole('button').map((each) => each.getAttribute('aria-label'))
  expect(names).toEqual(['Move Waveform', 'Float', 'Minimize', 'Zoom', 'More', 'More', 'Close Waveform'])
  await userEvent.click(screen.getByRole('button', { name: 'Minimize' }))
  expect(onMinimize).toHaveBeenCalledOnce()
  const [wide, narrow] = screen.getAllByRole('button', { name: 'More' })
  await userEvent.click(narrow!)
  expect(screen.getAllByRole('menuitem').map((row) => row.textContent)).toEqual(['Zoom', 'Float', 'Minimize others'])
  await userEvent.click(screen.getByRole('menuitem', { name: 'Minimize others' }))
  await userEvent.click(wide!)
  await userEvent.click(screen.getByRole('menuitem', { name: 'Minimize others' }))
  expect(onMinimizeOthers).toHaveBeenCalledTimes(2)
})

it('marks the panel with the keyboard, unless it is the only one', () => {
  const mark = '[data-panel-mark]'
  expect(show().container.querySelector(mark)).toBeNull()
  expect(show({ focused: true }).container.querySelector(mark)).not.toBeNull()
  expect(show({ focused: true, alone: true }).container.querySelector(mark)).toBeNull()
})

it('is moved by an arrow key on its handle', () => {
  const { onMove } = show()
  const handle = screen.getByRole('button', { name: 'Move Waveform' })
  fireEvent.keyDown(handle, { key: 'ArrowDown' })
  fireEvent.keyDown(handle, { key: 'ArrowDown', ctrlKey: true })
  fireEvent.keyDown(handle, { key: 'a' })
  expect(onMove.mock.calls).toEqual([['bottom']])
})

it('is dragged by its header, with its name at the pointer', async () => {
  const { onDragging } = show()
  const heading = screen.getByRole('heading')
  fireEvent.pointerDown(heading)
  const ghost = document.querySelector('[data-panel-ghost]')
  expect(ghost?.textContent).toBe('WaveformClip editor')
  const dataTransfer = { setData: vi.fn(), setDragImage: vi.fn(), effectAllowed: '' }
  fireEvent.dragStart(heading, { dataTransfer })
  expect(dataTransfer.setData).toHaveBeenCalledWith(PANEL_MIME, 'panel-1')
  expect(dataTransfer.setDragImage.mock.calls[0]?.[0]).toBe(ghost)
  fireEvent.dragEnd(heading)
  await waitFor(() => expect(onDragging.mock.calls).toEqual([[true], [false]]))
  expect(document.querySelector('[data-panel-ghost]')).toBeNull()
})

it('is let go by a drop that redraws it elsewhere, whose dragend nobody hears', async () => {
  const { onDragging } = show()
  fireEvent.dragStart(screen.getByRole('heading'), { dataTransfer: { setData: vi.fn(), setDragImage: vi.fn() } })
  cleanup()
  fireEvent.drop(document.body)
  await waitFor(() => expect(onDragging.mock.calls).toEqual([[true], [false]]))
  fireEvent.pointerDown(document.body)
  expect(onDragging).toHaveBeenCalledTimes(2)
})

it('has what only its kind does behind its own dots, and renames in place', async () => {
  const [onSelect, onRename] = [vi.fn(), vi.fn()]
  show({ menu: { entries: [{ kind: 'item', id: 'end', label: 'End session' }], onSelect }, onRename })
  const [own] = screen.getAllByRole('button', { name: 'More' })
  await userEvent.click(own!)
  await userEvent.click(screen.getByRole('menuitem', { name: 'End session' }))
  expect(onSelect).toHaveBeenCalledWith('end')
  await userEvent.click(own!)
  await userEvent.click(screen.getByRole('menuitem', { name: 'Rename' }))
  await userEvent.clear(screen.getByRole('textbox'))
  await userEvent.keyboard('Loudness{Enter}')
  expect(onRename.mock.calls).toEqual([['Loudness']])
  await userEvent.dblClick(screen.getByRole('heading', { name: 'Waveform' }))
  await userEvent.keyboard('x{Escape}')
  expect(onRename).toHaveBeenCalledOnce()
})

it('draws a plugin’s icon in the header’s own colour, and a web page’s as it is', () => {
  const picture = 'data:image/svg+xml,%3Csvg/%3E'
  const plugin = show({ subject: { name: 'New item', icon: { kind: 'plugin', picture }, owner: null, facts: ['Sample'] } })
  expect(plugin.container.querySelector('img')).toBeNull()
  expect(plugin.container.querySelector('.bg-current')).not.toBeNull()
  plugin.unmount()
  const page = show({ subject: { name: 'Docs', icon: { kind: 'page', picture }, owner: null, facts: [] } })
  expect(page.container.querySelector('img')?.getAttribute('src')).toBe(picture)
})

it('says nothing twice: not its name, nor one thing two ways', () => {
  show({ subject: { name: 'notes-app', icon: { kind: 'terminal' }, owner: 'Notes-app', facts: ['Terminal', 'notes-app', 'main', 'main'] } })
  screen.getByTitle('Terminal, main')
})

it('switches how it shows its thing, beside its name or from a menu in a narrower panel', async () => {
  const onChoose = vi.fn()
  const options = [{ id: 'preview', name: 'Preview' }, { id: 'source', name: 'Source' }]
  show({ modes: { label: 'Show as', options, chosen: 'preview', onChoose } })
  await userEvent.click(screen.getByRole('radio', { name: 'Source' }))
  for (const button of ['Show as', 'Panel menu']) {
    await userEvent.click(screen.getByRole('button', { name: button }))
    await userEvent.click(screen.getByRole('menuitemcheckbox', { name: 'Source' }))
  }
  expect(onChoose.mock.calls).toEqual([['source'], ['source'], ['source']])
})
