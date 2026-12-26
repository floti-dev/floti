import { fireEvent, render, screen } from '@testing-library/react'
import { expect, it, vi } from 'vitest'
import { ShellLostBar } from './ShellLostBar'

it('says which host the shell went with, and opens a new one', () => {
  const onNewShell = vi.fn()
  render(<ShellLostBar hostName="this PC’s host" onNewShell={onNewShell} />)
  expect(screen.getByRole('status').textContent).toBe('Shell lost: this PC’s host stoppedNew shell')
  fireEvent.click(screen.getByRole('button', { name: 'New shell' }))
  expect(onNewShell).toHaveBeenCalledOnce()
})
