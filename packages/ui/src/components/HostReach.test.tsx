import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { HostReachSettings, type HostReach } from './HostReach'

function show(overrides: Partial<HostReach> = {}) {
  const reach: HostReach = {
    anywhere: true,
    sshPort: 22,
    relay: '',
    joined: true,
    problem: null,
    onChange: vi.fn(async () => null),
    onNewAddress: vi.fn(async () => null),
    ...overrides
  }
  render(<HostReachSettings name="build-box" reach={reach} />)
  return reach
}

it('off, it is one switch and says what a relay sees', async () => {
  const reach = show({ anywhere: false, joined: false })
  expect(screen.getByText(/relay passes the traffic on and cannot read it/)).toBeTruthy()
  expect(screen.queryByRole('button', { name: 'New address' })).toBeNull()
  await userEvent.click(screen.getByRole('checkbox', { name: 'Reach this computer from anywhere, on build-box' }))
  expect(reach.onChange).toHaveBeenCalledWith({ reachAnywhere: true })
})

it('on, it says how it stands and takes a new address, a relay and a port', async () => {
  const reach = show()
  expect(screen.getByText('Connected to a relay')).toBeTruthy()
  await userEvent.click(screen.getByRole('button', { name: 'New address' }))
  expect(reach.onNewAddress).toHaveBeenCalledTimes(1)
  await userEvent.type(screen.getByRole('textbox', { name: /^Your own relay/ }), ' https://relay.example {Enter}')
  expect(reach.onChange).toHaveBeenCalledWith({ reachRelay: 'https://relay.example' })
  const port = screen.getByRole('textbox', { name: /^SSH port/ })
  await userEvent.clear(port)
  await userEvent.type(port, '2222{Enter}')
  expect(reach.onChange).toHaveBeenLastCalledWith({ reachSshPort: 2222 })
})

it('says what is in its way, and why a change was not kept', async () => {
  show({ joined: false, problem: 'No socket.', onNewAddress: async () => 'The disk is full.' })
  expect(screen.getByText('No socket.')).toBeTruthy()
  await userEvent.click(screen.getByRole('button', { name: 'New address' }))
  expect((await screen.findByRole('alert')).textContent).toBe('The change was not kept: The disk is full.')
})
