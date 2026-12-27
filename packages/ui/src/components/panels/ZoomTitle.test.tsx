import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { ZoomTitle } from './ZoomTitle'

it('says which panel is zoomed and how many others there are, maps them, and gives them back', async () => {
  const onRestore = vi.fn()
  const half = (x: number, zoomed: boolean) => ({ at: { x, y: 0, width: 0.5, height: 1 }, zoomed, floats: false })
  const { container, rerender } = render(<ZoomTitle layout={[]} parts={['Morning', 'Clip editor']} panels={[half(0, true), half(0.5, false)]} onRestore={onRestore} />)
  expect(screen.getByRole('heading').title).toBe('Morning › Clip editor')
  screen.getByText('Zoomed')
  screen.getByText('1 other panel')
  expect([...container.querySelectorAll('[data-panel-map] rect')].map((each) => each.classList.contains('fill-fg'))).toEqual([true, false])
  await userEvent.click(screen.getByRole('button', { name: 'Restore panels' }))
  expect(onRestore).toHaveBeenCalledOnce()
  rerender(<ZoomTitle parts={['a']} panels={[half(0, true), half(0.5, false), half(0.5, false)]} onRestore={onRestore} />)
  screen.getByText('2 other panels')
})
