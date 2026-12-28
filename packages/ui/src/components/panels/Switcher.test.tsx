import { fireEvent, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, it, vi } from 'vitest'
import { overlayOpen } from '../../lib/overlay'
import { Switcher, tileToward, type SwitcherTile } from './Switcher'

const WHOLE = { x: 0, y: 0, width: 1, height: 1 }
const tile = (name: string, more: Partial<SwitcherTile> = {}): SwitcherTile => ({
  key: name, name, state: 'idle', needing: 0, isGroup: false, isHere: false, age: '3h', facts: ['Idle', 'shop-tools'],
  panels: [{ id: name, rect: WHOLE, name, icon: { kind: 'session', backend: null }, state: 'idle' }], found: null, ...more
})
const TILES = [
  tile('Login redirect', { state: 'waiting', needing: 1, facts: ['shop-api'], age: '26m' }),
  tile('Warehouse', { isGroup: true, isHere: true, state: 'busy', facts: ['1 working', '1 idle'] }),
  tile('Storefront', { isGroup: true, needing: 2, facts: [] }),
  tile('Customer import')
]

function show() {
  const did = { onGo: vi.fn(), onDismiss: vi.fn() }
  const find = (typed: string): SwitcherTile[] => TILES.filter(({ name }) => name.toLowerCase().includes(typed))
  render(<Switcher find={find} first={(tiles) => tiles.find(({ name }) => name === 'Storefront')?.key ?? null} {...did} />)
  return did
}
const chosen = (): string | null => screen.getByRole('option', { selected: true }).getAttribute('data-switcher-tile')

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn()
})

it('says each one’s state, name, age and what is in it, and which is here', () => {
  show()
  expect(screen.getAllByRole('option').map((each) => each.getAttribute('aria-label'))).toEqual([
    'Login redirect, Needs you, shop-api, 26m',
    'Warehouse, 1 working, 1 idle, Here',
    'Storefront, 2 need you, 3h',
    'Customer import, Idle, shop-tools, 3h'
  ])
  expect(overlayOpen()).toBe(true)
})

it('goes to the one it starts at with Enter, another by the arrows, and one pressed', async () => {
  const { onGo } = show()
  expect(chosen()).toBe('Storefront')
  await userEvent.keyboard('{Enter}')
  await userEvent.keyboard('{ArrowRight}{Enter}')
  await userEvent.click(screen.getByRole('option', { name: /^Login/ }))
  expect(onGo.mock.calls.map(([each]) => (each as SwitcherTile).name)).toEqual(['Storefront', 'Customer import', 'Login redirect'])
})

it('filters by what is typed, from the start again', async () => {
  const { onGo } = show()
  await userEvent.keyboard('{ArrowLeft}cust')
  expect(chosen()).toBe('Customer import')
  await userEvent.keyboard('zz')
  expect(screen.getByText('No results')).toBeTruthy()
  await userEvent.keyboard('{Enter}')
  expect(onGo).not.toHaveBeenCalled()
})

it('is left by Escape or a press outside', async () => {
  const { onDismiss, onGo } = show()
  await userEvent.keyboard('{Escape}')
  fireEvent.mouseDown(screen.getByRole('dialog').parentElement!)
  expect(onDismiss).toHaveBeenCalledTimes(2)
  expect(onGo).not.toHaveBeenCalled()
})

it('marks the panel that was found, and names one with no place in the plan', () => {
  const panel = { id: 'a', rect: WHOLE, name: 'Label printer', icon: null }
  const inPlan = tile('One', { panels: [panel], found: { id: 'a', name: 'Label printer' } })
  const apart = tile('Two', { panels: [panel], found: { id: 'b', name: 'Dev server' } })
  const { container } = render(<Switcher find={() => [inPlan, apart]} first={() => null} onGo={vi.fn()} onDismiss={vi.fn()} />)
  expect(container.ownerDocument.querySelectorAll('[data-found]')).toHaveLength(1)
  screen.getByText('Dev server')
})

it('goes by the arrows in both directions, and round', () => {
  // Three to a row, seven of them.
  const from = (key: string, at: number): number | null => tileToward(key, at, 7, 3)
  expect([from('ArrowRight', 6), from('ArrowLeft', 0)]).toEqual([0, 6])
  expect([from('ArrowDown', 1), from('ArrowDown', 5), from('ArrowDown', 6)]).toEqual([4, 6, 0])
  expect([from('ArrowUp', 4), from('ArrowUp', 0), from('ArrowUp', 2)]).toEqual([1, 6, 6])
  expect(from('Home', 0)).toBeNull()
  expect(tileToward('ArrowDown', 0, 0, 1)).toBeNull()
})
