import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { PanelKeySetting } from './PanelKeySetting'

function show(value: string | null = null) {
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

it('is given up by a press elsewhere', async () => {
  const { onGiveUp } = show()
  await userEvent.click(screen.getByRole('button', { name: 'Ctrl+Space' }))
  await userEvent.click(document.body)
  expect(onGiveUp).toHaveBeenCalledOnce()
  await screen.findByRole('button', { name: 'Ctrl+Space' })
})

it('says which key it refuses, until the next try', async () => {
  const { onChange, press } = show()
  await userEvent.click(screen.getByRole('button', { name: 'Ctrl+Space' }))
  press('Ctrl+KeyC')
  await screen.findByText('Ctrl+C can’t be used')
  expect(onChange).not.toHaveBeenCalled()
  await userEvent.click(screen.getByRole('button', { name: 'Ctrl+Space' }))
  expect(screen.queryByText('Ctrl+C can’t be used')).toBeNull()
})

it('goes back to the default', async () => {
  const { onChange } = show('Ctrl+KeyB')
  await userEvent.click(screen.getByRole('button', { name: 'Reset' }))
  expect(onChange).toHaveBeenCalledWith(null)
})
