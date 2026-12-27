import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { PanelTabs, tabsThatFit, type PanelTab } from './PanelTabs'

const tab = (id: string, replacedNext = false): PanelTab => ({
  id,
  subject: { name: `The ${id}`, icon: { kind: 'file' }, owner: null, facts: [] },
  replacedNext
})

function show(tabs: readonly PanelTab[], front: string) {
  const calls = { onShow: vi.fn(), onClose: vi.fn() }
  return { ...calls, ...render(<PanelTabs tabs={tabs} front={front} {...calls} />) }
}

beforeEach(() => {
  vi.stubGlobal('ResizeObserver', class { observe = vi.fn(); disconnect = vi.fn() })
})
afterEach(() => {
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

it('has no row for a thing by itself', () => {
  expect(show([tab('note')], 'note').container.childElementCount).toBe(0)
})

it('says which is in front and which is replaced next', () => {
  show([tab('note'), tab('page', true)], 'page')
  expect(screen.getAllByRole('tab').map((each) => [each.textContent, each.ariaSelected])).toEqual([['The note', 'false'], ['The page', 'true']])
  expect(screen.getByRole('tab', { name: 'The page' }).title).toContain('Replaced next')
})

it('shows a tab with a press, and closes one with its cross or a middle press', async () => {
  const { onShow, onClose } = show([tab('note'), tab('page')], 'page')
  await userEvent.click(screen.getByRole('tab', { name: 'The note' }))
  expect(onShow).toHaveBeenCalledExactlyOnceWith('note', false)
  await userEvent.click(screen.getByRole('button', { name: 'Close The page' }))
  fireEvent(screen.getByRole('tab', { name: 'The note' }), new MouseEvent('auxclick', { bubbles: true, button: 1 }))
  expect(onClose.mock.calls).toEqual([['page'], ['note']])
})

it('goes round with the arrows', () => {
  const { onShow } = show([tab('a'), tab('b'), tab('c')], 'c')
  fireEvent.keyDown(screen.getByRole('tab', { name: 'The c' }), { key: 'ArrowRight' })
  fireEvent.keyDown(screen.getByRole('tab', { name: 'The c' }), { key: 'ArrowLeft' })
  expect(onShow.mock.calls).toEqual([['a', true], ['b', true]])
})

it('has a menu of them all where they do not fit, the one in front always in the row', async () => {
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(100)
  vi.spyOn(Element.prototype, 'clientWidth', 'get').mockReturnValue(310)
  const { onShow } = show(['a', 'b', 'c', 'd', 'e'].map((id) => tab(id, id === 'e')), 'e')
  expect(screen.getAllByRole('tab').map((each) => each.textContent)).toEqual(['The a', 'The e'])
  await userEvent.click(screen.getByRole('button', { name: '3 more tabs' }))
  screen.getByText('5 tabs')
  expect(screen.getAllByRole('option').map((each) => each.textContent)).toEqual(['The aKept', 'The bKept', 'The cKept', 'The dKept', 'The eReplaced next'])
  await userEvent.click(screen.getByRole('option', { name: /The c/ }))
  expect(onShow).toHaveBeenCalledExactlyOnceWith('c', false)
  cleanup()
})

it('gives the room to as many as fit', () => {
  const four = [100, 100, 100, 100]
  expect(tabsThatFit(four, 0, 409, 40)).toEqual([0, 1, 2, 3])
  expect(tabsThatFit(four, 0, 408, 40)).toEqual([0, 1, 2])
  expect(tabsThatFit(four, 3, 260, 40)).toEqual([0, 3])
  expect(tabsThatFit([100, 250, 100], 1, 200, 40)).toEqual([1])
})
