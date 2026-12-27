import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { NeedsYou } from '../NeedsYou'
import { GroupEmpty } from './GroupEmpty'
import { GroupIcon } from './GroupIcon'
import { groupHolds } from './groupWords'

it('draws a different icon for each layout', () => {
  const half = { x: 0, y: 0, width: 0.5, height: 1 }
  const drawn = [[], [half, { ...half, x: 0.5 }], [{ ...half, width: 1, height: 0.5 }, { ...half, width: 1, y: 0.5, height: 0.5 }]].map(
    (layout) => render(<GroupIcon layout={layout} />).container.innerHTML
  )
  expect(new Set(drawn).size).toBe(3)
})

it('says what a group holds in one word', () => {
  expect([
    groupHolds({ sessions: 2, panels: 3, ended: 1 }),
    groupHolds({ sessions: 0, panels: 1, ended: 1 }),
    groupHolds({ sessions: 0, panels: 0, ended: 2 }),
    groupHolds({ sessions: 0, panels: 0, ended: 0 })
  ]).toEqual(['2 sessions', '1 panel', '2 ended', 'empty'])
})

it('counts what needs the user', () => {
  const words = [undefined, 1, 3].map((count) => render(<NeedsYou count={count} />).container.textContent)
  expect(words).toEqual(['Needs you', '1 needs you', '3 need you'])
})

it('lists the ended sessions of a group with no panels to resume, and asks what to add', async () => {
  const [onResume, onAdd] = [vi.fn(), vi.fn()]
  render(<GroupEmpty ended={[{ panel: 4, name: 'payroll', backend: null }]} resuming={false} onResume={onResume} onAdd={onAdd} />)
  await userEvent.click(screen.getByRole('button', { name: /Resume/ }))
  expect(onResume).toHaveBeenCalledWith(4)
  await userEvent.click(screen.getByRole('button', { name: 'Add panel' }))
  expect(onAdd).toHaveBeenCalledOnce()
})
