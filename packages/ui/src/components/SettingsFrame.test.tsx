import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { SettingsFrame } from './SettingsFrame'

it('shows the sections in place of the one picked where there is no room for both, until one is picked', async () => {
  const onSelect = vi.fn()
  render(
    <SettingsFrame current="general" onSelect={onSelect}>
      <p>General’s rows</p>
    </SettingsFrame>
  )
  const isAway = (element: HTMLElement): boolean => element.closest('.hidden') !== null
  const list = screen.getByRole('navigation', { name: 'Settings sections' })
  const rows = screen.getByText('General’s rows')
  expect([isAway(list), isAway(rows)]).toEqual([true, false])
  await userEvent.click(screen.getByRole('button', { name: 'Sections' }))
  expect([isAway(list), isAway(rows)]).toEqual([false, true])
  await userEvent.click(screen.getByRole('button', { name: 'Browser' }))
  expect(onSelect).toHaveBeenCalledWith('browser')
  expect([isAway(list), isAway(rows)]).toEqual([true, false])
})
