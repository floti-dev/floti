import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { COPY_REFUSED } from '../lib/copyFeedback'
import { AddPhoneDialog, type AddPhoneDialogProps } from './AddPhoneDialog'

const CODE = { text: 'floti:1:abc', rows: ['1101', '0000', '0110', '1111'] }

function show(overrides: Partial<AddPhoneDialogProps> = {}) {
  const props: AddPhoneDialogProps = {
    title: 'Add phone',
    computer: 'This PC',
    code: CODE,
    turnsOnReach: false,
    problem: null,
    added: null,
    onCopy: vi.fn(async () => true),
    onRetry: vi.fn(),
    onClose: vi.fn(),
    ...overrides
  }
  render(<AddPhoneDialog {...props} />)
  return props
}

it('draws the code’s dark modules inside a margin of four, and copies its text', async () => {
  const { onCopy } = show()
  const qr = screen.getByRole('img', { name: 'QR code' })
  expect(qr.getAttribute('viewBox')).toBe('0 0 12 12')
  expect(qr.querySelector('path')?.getAttribute('d')).toBe(
    'M4 4h2v1h-2zM7 4h1v1h-1zM5 6h2v1h-2zM4 7h4v1h-4z'
  )
  expect(document.body.textContent).not.toContain(CODE.text)
  expect(document.querySelector('[data-add-phone-turns-on]')).toBeNull()
  await userEvent.click(screen.getByRole('button', { name: 'Copy code' }))
  expect(onCopy).toHaveBeenCalledWith(CODE.text)
  expect(await screen.findByRole('button', { name: 'Copied' })).toBeTruthy()
})

it('says a copy the clipboard refused', async () => {
  show({ onCopy: async () => false })
  await userEvent.click(screen.getByRole('button', { name: 'Copy code' }))
  expect((await screen.findByRole('alert')).textContent).toBe(COPY_REFUSED)
})

it('says that reaching the computer is turned on, and what it waits for', async () => {
  const { onClose } = show({ code: null, turnsOnReach: true })
  expect(screen.getByRole('status').textContent).toBe('Connecting…')
  expect(screen.getByText('Adding a phone allows access to This PC from any network.')).toBeTruthy()
  await userEvent.click(screen.getByRole('button', { name: 'Cancel' }))
  expect(onClose).toHaveBeenCalledTimes(1)
})

it('names the phone that came, with no code left, and closes on Done', async () => {
  const { onClose } = show({ code: null, turnsOnReach: true, added: 'Pixel 11' })
  expect(screen.getByRole('status').textContent).toBe('Pixel 11 added')
  expect(screen.queryByRole('img')).toBeNull()
  await userEvent.click(screen.getByRole('button', { name: 'Done' }))
  expect(onClose).toHaveBeenCalledTimes(1)
})

it('says why there is no code, and tries again', async () => {
  const { onRetry } = show({ code: null, problem: 'The disk is full.' })
  expect(screen.getByRole('alert').textContent).toBe('The disk is full.')
  await userEvent.click(screen.getByRole('button', { name: 'Try again' }))
  expect(onRetry).toHaveBeenCalledTimes(1)
})
