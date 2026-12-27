import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { PanelKeySetting } from './PanelKeySetting'

function show(value = 'Ctrl+Space') {
  let answer: (key: string | null) => void = () => undefined
  const did = { onChange: vi.fn(), onGiveUp: vi.fn(() => answer(null)) }
  const record = vi.fn(() => new Promise<string | null>((resolve) => (answer = resolve)))
  return { ...did, record, press: (key: string | null) => answer(key), ...render(<PanelKeySetting value={value} record={record} {...did} />) }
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

it('goes back to the default', async () => {
  const { onChange } = show('Ctrl+KeyB')
  await userEvent.click(screen.getByRole('button', { name: 'Reset' }))
  expect(onChange).toHaveBeenCalledWith('Ctrl+Space')
})
