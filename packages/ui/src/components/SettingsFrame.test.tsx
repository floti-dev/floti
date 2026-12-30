import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { SettingsFrame } from './SettingsFrame'
import { SettingsPane } from './SettingsPane'
import type { SettingsSectionId } from './SettingsSections'
import { BUILDBOX, settingsData } from './settings/settings.testkit'

const CHOICE = {
  hosts: [
    { id: 'local', name: 'This PC', remote: false },
    { id: 'h1', name: 'buildbox', remote: true }
  ],
  host: 'h1',
  onHostChange: vi.fn()
}

it('shows the sections in place of the one picked where there is no room for both, until one is picked', async () => {
  const onSelect = vi.fn()
  render(
    <SettingsFrame data={settingsData()} current="keyboard" onSelect={onSelect}>
      <p>Keyboard’s rows</p>
    </SettingsFrame>
  )
  const isAway = (element: HTMLElement): boolean => element.closest('.hidden') !== null
  const list = screen.getByRole('navigation', { name: 'Settings sections' })
  const rows = screen.getByText('Keyboard’s rows')
  expect([isAway(list), isAway(rows)]).toEqual([true, false])
  await userEvent.click(screen.getByRole('button', { name: 'Sections' }))
  expect([isAway(list), isAway(rows)]).toEqual([false, true])
  await userEvent.click(screen.getByRole('button', { name: 'Terminal' }))
  expect(onSelect).toHaveBeenCalledWith('terminal')
  expect([isAway(list), isAway(rows)]).toEqual([true, false])
})

it('puts the list away for a page opened from outside, also the one that is there', async () => {
  const draw = (opened: number) => (
    <SettingsFrame data={settingsData()} current="keyboard" opened={opened} onSelect={vi.fn()}>
      <p>Keyboard’s rows</p>
    </SettingsFrame>
  )
  const { rerender } = render(draw(0))
  await userEvent.click(screen.getByRole('button', { name: 'Sections' }))
  rerender(draw(1))
  expect(screen.getByRole('navigation', { name: 'Settings sections' }).closest('.hidden')).not.toBeNull()
  expect(screen.getByText('Keyboard’s rows').closest('.hidden')).toBeNull()
})

it('has a header with a way to close only as a page of its own', async () => {
  const onClose = vi.fn()
  const { rerender } = render(<SettingsFrame data={settingsData()} current="keyboard" onSelect={vi.fn()} onClose={onClose}>rows</SettingsFrame>)
  expect(screen.getByRole('heading', { level: 1, name: 'Settings' })).toBeTruthy()
  await userEvent.click(screen.getByRole('button', { name: 'Close Settings' }))
  expect(onClose).toHaveBeenCalledTimes(1)
  rerender(<SettingsFrame data={settingsData()} current="keyboard" onSelect={vi.fn()}>rows</SettingsFrame>)
  expect(screen.queryByRole('heading', { level: 1 })).toBeNull()
})

it('has the computer picker on every page whose values a computer keeps, and on no other', async () => {
  const draw = (section: SettingsSectionId, choice?: typeof CHOICE) => (
    <SettingsFrame data={settingsData()} current={section} onSelect={vi.fn()} choice={choice}>
      <SettingsPane {...settingsData({ section, host: BUILDBOX })} />
    </SettingsFrame>
  )
  const { rerender } = render(draw('sessions', CHOICE))
  const picker = (): HTMLElement | null => screen.queryByRole('radiogroup', { name: /host|computer/i })
  await userEvent.click(screen.getByRole('radio', { name: 'This PC' }))
  expect(CHOICE.onHostChange).toHaveBeenCalledWith('local')
  for (const section of ['archive', 'agents', 'permissions', 'programs', 'workspace', 'sharing', 'updates'] as const) {
    rerender(draw(section, CHOICE))
    expect(picker(), section).not.toBeNull()
  }
  // Computers & phones is a list of them, each row picking its own.
  for (const section of ['appearance', 'keyboard', 'terminal', 'browser', 'computers'] as const) {
    rerender(draw(section, CHOICE))
    expect(picker(), section).toBeNull()
  }
  rerender(draw('sessions'))
  expect(picker()).toBeNull()
})

it('leads back from an inner page to the one it is opened from', async () => {
  const onSelect = vi.fn()
  render(
    <SettingsFrame data={settingsData()} current="archive" onSelect={onSelect}>
      <SettingsPane {...settingsData({ section: 'archive' })} />
    </SettingsFrame>
  )
  await userEvent.click(document.querySelector('[data-settings-back]')!)
  expect(onSelect).toHaveBeenCalledWith('sessions')
})
