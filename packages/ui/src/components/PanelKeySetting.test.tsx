import { act, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { keysBeside, PanelKeySetting, type KeySetting, type PressHeard } from './PanelKeySetting'

function show(value: string | null = null, setting: KeySetting | 'speechKey' = 'panelKey', taken: readonly string[] = []) {
  let answer: (key: string | null) => void = () => undefined
  const did = { onChange: vi.fn(), onGiveUp: vi.fn(() => answer(null)) }
  let hear: (heard: PressHeard) => void = () => undefined
  const record = vi.fn((onHeard: (heard: PressHeard) => void) => {
    hear = onHeard
    return new Promise<string | null>((resolve) => (answer = resolve))
  })
  return { ...did, record, hear: (held: string, refused: string | null = null) => act(() => hear({ held, refused })), press: (key: string | null) => answer(key), ...render(<PanelKeySetting setting={setting} value={value} taken={taken} record={record} {...did} />) }
}

it('takes the next key pressed', async () => {
  const { onChange, press } = show()
  await userEvent.click(screen.getByRole('button', { name: 'Ctrl+Space' }))
  screen.getByRole('button', { name: 'Press a key…' })
  press('Ctrl+KeyB')
  await screen.findByRole('button', { name: 'Ctrl+Space' })
  expect(onChange).toHaveBeenCalledExactlyOnceWith('Ctrl+KeyB')
})

it('stays as it was when it is given up, by another press or by leaving', async () => {
  const { onChange, onGiveUp, record, unmount } = show()
  await userEvent.click(screen.getByRole('button', { name: 'Ctrl+Space' }))
  await userEvent.click(screen.getByRole('button', { name: 'Press a key…' }))
  await userEvent.click(await screen.findByRole('button', { name: 'Ctrl+Space' }))
  expect(record).toHaveBeenCalledTimes(2)
  unmount()
  expect(onGiveUp).toHaveBeenCalledTimes(2)
  expect(onChange).not.toHaveBeenCalled()
})

it('is given up by a press elsewhere', async () => {
  const { onGiveUp } = show()
  await userEvent.click(screen.getByRole('button', { name: 'Ctrl+Space' }))
  await userEvent.click(document.body)
  expect(onGiveUp).toHaveBeenCalledOnce()
  await screen.findByRole('button', { name: 'Ctrl+Space' })
})

it('shows the modifiers that are down, and says which key it refuses while it waits on', async () => {
  const { onChange, hear, press } = show()
  await userEvent.click(screen.getByRole('button', { name: 'Ctrl+Space' }))
  hear('Ctrl+')
  screen.getByRole('button', { name: 'Ctrl+…' })
  hear('Ctrl+', 'Ctrl+KeyC')
  hear('')
  expect(screen.getByRole('status').title).toBe('Ctrl+C can’t be used')
  screen.getByText('Choose another key')
  screen.getByRole('button', { name: 'Press a key…' })
  expect(onChange).not.toHaveBeenCalled()
  press('Ctrl+KeyB')
  await screen.findByRole('button', { name: 'Ctrl+Space' })
  expect(onChange).toHaveBeenCalledExactlyOnceWith('Ctrl+KeyB')
  expect(screen.queryByText('Choose another key')).toBeNull()
})

it.each([
  ['nextSessionKey', 'Next session or group', 'Ctrl+Shift+↓'],
  ['previousSessionKey', 'Previous session or group', 'Ctrl+Shift+↑']
] as const)('is each key that goes to a session too: %s', (setting, label, key) => {
  show(null, setting)
  screen.getByText(label)
  screen.getByRole('button', { name: key })
})

it('goes back to the default', async () => {
  const { onChange } = show('Ctrl+KeyB')
  await userEvent.click(screen.getByRole('button', { name: 'Reset' }))
  expect(onChange).toHaveBeenCalledWith(null)
})

it.each([
  ['panelKey', 'Ctrl+KeyB', 'Ctrl+Space'],
  ['speechKey', 'ShiftRight', 'ControlRight']
] as const)('does not go back to a default that is another of Floti’s keys: %s', async (setting, value, standard) => {
  const { onChange } = show(value, setting, [standard])
  await userEvent.click(screen.getByRole('button', { name: 'Reset' }))
  screen.getByText(setting === 'speechKey' ? 'Right Ctrl can’t be used' : 'Choose another key')
  expect(onChange).not.toHaveBeenCalled()
})

it('must not be any of the others, chosen or standard', () => {
  const values = { panelKey: 'F9', nextSessionKey: null, previousSessionKey: null, speechKey: 'Ctrl+Space' }
  expect(keysBeside('panelKey', values)).toEqual(['Ctrl+Shift+ArrowDown', 'Ctrl+Shift+ArrowUp', 'Ctrl+Space'])
  expect(keysBeside('speechKey', values)).toEqual(['F9', 'Ctrl+Shift+ArrowDown', 'Ctrl+Shift+ArrowUp'])
})

it('takes a modifier alone for the key to talk, and names it as the keyboard does', async () => {
  const { onChange, hear, press } = show(null, 'speechKey')
  await userEvent.click(screen.getByRole('button', { name: 'Right Ctrl' }))
  hear('Ctrl+', 'Ctrl+Space')
  screen.getByText('Ctrl+Space can’t be used')
  press('ShiftRight')
  await screen.findByRole('button', { name: 'Right Ctrl' })
  expect(onChange).toHaveBeenCalledExactlyOnceWith('ShiftRight')
})
