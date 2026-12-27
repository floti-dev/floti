import { createEvent, fireEvent, render, screen } from '@testing-library/react'
import { expect, it, vi } from 'vitest'
import { DropTarget, nearestEdge, type DropTargetProps } from './DropTarget'
import { PANEL_MIME } from './usePanelDrag'

function show(more: Partial<DropTargetProps> = {}, size = { width: 800, height: 600 }) {
  const onDrop = vi.fn()
  const { container } = render(<DropTarget active does="open" onDrop={onDrop} {...more} />)
  const target = container.querySelector<HTMLElement>('[data-drop-target]')!
  target.getBoundingClientRect = () => new DOMRect(0, 0, size.width, size.height)
  const send = (type: 'dragEnter' | 'dragOver' | 'dragLeave' | 'drop', x = 0, y = 0, mime = PANEL_MIME): boolean => {
    const event = createEvent[type](target, { dataTransfer: { types: [mime], getData: () => 'panel-1' } })
    Object.defineProperties(event, { clientX: { value: x }, clientY: { value: y } })
    fireEvent(target, event)
    return event.defaultPrevented
  }
  const over = (x: number, y: number): boolean => {
    send('dragEnter')
    return send('dragOver', x, y)
  }
  return { onDrop, send, over }
}

it('finds the nearest edge a drop may take', () => {
  expect([nearestEdge(0.9, 0.5, () => true), nearestEdge(0.4, 0.1, () => true)]).toEqual(['right', 'top'])
  expect(nearestEdge(0.9, 0.4, (edge) => edge !== 'right')).toBe('top')
  expect(nearestEdge(0.9, 0.4, () => false)).toBeNull()
})

it('says where it lands, and lands there', () => {
  const { onDrop, send, over } = show()
  expect(over(700, 300)).toBe(true)
  expect(screen.getByRole('status').textContent).toBe('Open on the right')
  send('drop', 10, 300)
  expect(onDrop).toHaveBeenCalledWith('panel-1', 'right')
  expect(screen.getByRole('status').textContent).toBe('')
})

it('says a move, and takes an empty arrangement whole', () => {
  const { send, over, onDrop } = show({ does: 'move', empty: true })
  over(700, 300)
  screen.getByText('Move here')
  send('drop')
  expect(onDrop).toHaveBeenCalledWith('panel-1', 'whole')
})

it('does not halve a panel that is too small for it', () => {
  const { over } = show({}, { width: 390, height: 600 })
  over(380, 200)
  screen.getByText('Open above')
  expect(show({}, { width: 390, height: 270 }).over(380, 200)).toBe(false)
})

it('takes no other drag, and nothing once the drag has left', () => {
  const { onDrop, send, over } = show()
  expect(send('dragOver', 700, 300, 'text/plain')).toBe(false)
  over(700, 300)
  send('dragLeave')
  expect(screen.getByRole('status').textContent).toBe('')
  send('drop', 700, 300)
  expect(onDrop).not.toHaveBeenCalled()
})
